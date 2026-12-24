use colab_server::engine::{Core, Emit};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ClientConfig};
use rmcp::transport::{StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

type Events = Arc<Mutex<Vec<(String, Value)>>>;

#[tokio::test(flavor = "multi_thread")]
async fn claude_drives_an_open_notebook_over_mcp_and_the_app_follows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("analysis.ipynb");
    let cell = json!({"cell_type": "code", "id": "setup", "metadata": {}, "execution_count": null, "outputs": [], "source": "data = [3, 1, 2]"});
    std::fs::write(&path, json!({"nbformat": 4, "nbformat_minor": 5, "metadata": {"kernelspec": {"name": "python3"}}, "cells": [cell]}).to_string()).unwrap();

    let events = Events::default();
    let sink = events.clone();
    let emit: Emit = Arc::new(move |name, payload| sink.lock().unwrap().push((name.into(), payload)));
    let core = Core::with_secrets(emit, dirs::data_dir().unwrap().join("dev.colab-app"), "colab-app-tests");

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    tokio::spawn(colab_server::mcp::serve(core.clone(), port));
    let url = format!("http://127.0.0.1:{port}/mcp");
    let deadline = Instant::now() + Duration::from_secs(5);
    while tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() {
        assert!(Instant::now() < deadline, "mcp server never listened");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let client = ClientConfig::default().serve(StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(url.clone()))).await.unwrap();
    let call = async |name: &'static str, args: Value| {
        let r = client.call_tool(CallToolRequestParams::new(name).with_arguments(args.as_object().cloned().unwrap_or_default())).await.unwrap();
        let r = serde_json::to_value(r).unwrap();
        (r["content"][0]["text"].as_str().unwrap_or_default().to_string(), r["isError"] == true)
    };

    assert_eq!(call("list_notebooks", json!({})).await, (String::new(), false));
    let (p, err) = call("open_notebook", json!({"path": path})).await;
    assert!(!err && p.ends_with("analysis.ipynb"), "{p}");
    assert!(events.lock().unwrap().iter().any(|(n, v)| n == "agent-open" && v["path"] == p.as_str()), "app window was not asked to show the notebook");
    assert_eq!(call("list_notebooks", json!({})).await, (p.clone(), false));
    assert_eq!(call("connect_kernel", json!({"path": p, "runtime": "local"})).await, ("connected (idle)".into(), false));
    assert_eq!(call("connect_kernel", json!({"path": p, "runtime": "local"})).await, ("already connected (idle)".into(), false));
    let (status, _) = call("kernel_status", json!({"path": p})).await;
    assert_eq!(serde_json::from_str::<Value>(&status).unwrap(), json!({"status": "idle", "kernel": {"kind": "local", "type": core.machine().kernels[0].id}, "host": core.machine().name}));
    let (id, err) = call("insert_cell", json!({"path": p, "index": 99, "source": "data.sort()\nprint('sorted', data)\ndata[-1] * 10"})).await;
    assert!(!err && !id.is_empty());
    let focus = events.lock().unwrap().iter().any(|(n, v)| n == "agent-focus" && v["cell_id"] == id.as_str() && v["path"] == p.as_str());
    let shown = events.lock().unwrap().iter().any(|(n, v)| n == "notebook-changed" && v["notebook"]["cells"][1]["source"].as_str().is_some_and(|s| s.contains("data.sort()")));
    assert!(focus && shown, "app was not told to show the inserted cell");

    assert_eq!(call("run_cell", json!({"path": p, "cell_id": "setup"})).await, (String::new(), false));
    assert_eq!(call("set_env", json!({"path": p, "env": {"S3_BUCKET": "s3://team-data", "AWS_REGION": "ap-south-1"}})).await, ("set AWS_REGION, S3_BUCKET".into(), false));
    let (err_text, err) = call("set_env", json!({"path": p, "env": {"A=B": "x"}})).await;
    assert!(err && err_text.contains("invalid environment variable name"), "{err_text}");
    assert_eq!(call("edit_cell", json!({"path": p, "cell_id": id, "source": "import os\ndata.sort()\nprint('sorted', data, os.environ['S3_BUCKET'], os.environ['AWS_REGION'])\ndata[-1] * 10"})).await.1, false);
    assert_eq!(call("run_cell", json!({"path": p, "cell_id": id})).await, ("sorted [1, 2, 3] s3://team-data ap-south-1\n30".into(), false));
    let streamed = events.lock().unwrap().iter().any(|(n, v)| n == "cell-outputs" && v["cell_id"] == id.as_str() && v["running"] == false && v["execution_count"] == 2);
    assert!(streamed, "outputs were not streamed to the app");

    assert_eq!(call("edit_cell", json!({"path": p, "cell_id": id, "source": "import time\nfor i in range(3): print(i)\n1 / 0"})).await.1, false);
    let (out, err) = call("run_cell", json!({"path": p, "cell_id": id})).await;
    assert!(!err && out.starts_with("0\n1\n2\nZeroDivisionError: division by zero\n") && !out.contains('\x1b'), "{out}");

    let (text, _) = call("read_notebook", json!({"path": p})).await;
    assert!(text.starts_with("### cell 0 id=setup code [1]\ndata = [3, 1, 2]\n\n### cell 1 id="), "{text}");
    assert!(text.contains(&format!("id={id} code [3]\nimport time")) && text.contains("--- outputs\n0\n1\n2\nZeroDivisionError"), "{text}");

    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(&path).unwrap().contains("ZeroDivisionError") {
        assert!(Instant::now() < deadline, "run was not saved to disk");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    assert_eq!(call("delete_cell", json!({"path": p, "cell_id": id})).await.1, false);
    assert_eq!(core.notebook(&p).unwrap().cells.len(), 1);
    let (msg, err) = call("read_notebook", json!({"path": dir.path().join("other.ipynb")})).await;
    assert!(err && msg.contains("not open"), "{msg}");
    let fresh = dir.path().join("new.ipynb");
    let (q, err) = call("open_notebook", json!({"path": fresh})).await;
    assert!(!err && fresh.exists(), "{q}");
    assert_eq!(call("insert_cell", json!({"path": q, "index": 0, "source": "# Notes", "markdown": true})).await.1, false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while nb::Notebook::parse(&std::fs::read_to_string(&fresh).unwrap()).unwrap().cells.first().is_none_or(|c| c.source != "# Notes") {
        assert!(Instant::now() < deadline, "created notebook never saved the inserted cell");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (msg, err) = call("open_notebook", json!({"path": "relative.ipynb"})).await;
    assert!(err && msg.contains("absolute .ipynb"), "{msg}");

    let browser = reqwest::Client::new().post(&url).header("Origin", "https://evil.example").header("Content-Type", "application/json").header("Accept", "application/json, text/event-stream")
        .body(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string()).send().await.unwrap();
    assert_eq!(browser.status(), 403);
    assert_eq!(call("release_kernel", json!({"path": p})).await, ("released".into(), false));
    let (status, _) = call("kernel_status", json!({"path": p})).await;
    assert_eq!(serde_json::from_str::<Value>(&status).unwrap(), json!({"status": "disconnected", "kernel": null, "host": null}));
    let (out, _) = call("run_cell", json!({"path": p, "cell_id": "setup"})).await;
    assert_eq!(out, "");
    assert_eq!(call("release_kernel", json!({"path": p})).await, ("released".into(), false));

    assert_eq!(call("close_notebook", json!({"path": p})).await, ("closed".into(), false));
    assert!(events.lock().unwrap().iter().any(|(n, v)| n == "agent-close" && v["path"] == p.as_str()), "app window was not asked to close the notebook");
    assert_eq!(call("list_notebooks", json!({})).await, (q.clone(), false));
    let (msg, err) = call("read_notebook", json!({"path": p})).await;
    assert!(err && msg.contains("not open"), "{msg}");
    assert!(std::fs::read_to_string(&path).unwrap().contains("data = [3, 1, 2]"));
}

async fn bridged(url: String, start: impl Fn() -> std::io::Result<()> + Send + Sync + 'static) -> tokio::io::DuplexStream {
    let (client_side, bridge_side) = tokio::io::duplex(1 << 16);
    let (bridge_in, bridge_out) = tokio::io::split(bridge_side);
    tokio::spawn(async move { colab_server::bridge::bridge(&url, start, bridge_in, bridge_out).await });
    client_side
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_only_looks_around_starts_nothing_and_contacts_no_server() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let url = format!("http://{}/mcp", server.local_addr().unwrap());
    let starts = Arc::new(Mutex::new(0));
    let count = starts.clone();
    let (reading, mut writing) = tokio::io::split(bridged(url, move || { *count.lock().unwrap() += 1; Ok(()) }).await);
    let mut replies = BufReader::new(reading).lines();

    for message in [
        json!({"jsonrpc": "2.0", "id": "discover", "method": "server/discover", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}}),
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {"roots": {}}, "clientInfo": {"name": "claude-code", "version": "2.1.0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    ] {
        writing.write_all(format!("{message}\n").as_bytes()).await.unwrap();
    }
    let mut next = async || serde_json::from_str::<Value>(&tokio::time::timeout(Duration::from_secs(5), replies.next_line()).await.unwrap().unwrap().unwrap()).unwrap();

    assert_eq!(next().await["error"]["code"], -32601);
    let initialized = next().await;
    assert_eq!((&initialized["id"], &initialized["result"]["protocolVersion"]), (&json!(0), &json!("2025-06-18")));
    assert!(initialized["result"]["capabilities"]["tools"].is_object() && initialized["result"]["serverInfo"]["name"].is_string(), "{initialized}");
    assert_eq!(next().await, json!({"jsonrpc": "2.0", "id": 1, "result": {}}));
    assert!(next().await["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "run_cell"));
    assert_eq!(*starts.lock().unwrap(), 0);
    assert_eq!(server.accept().map(drop).unwrap_err().kind(), std::io::ErrorKind::WouldBlock, "the bridge contacted the server");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stdio_bridge_starts_the_server_on_the_first_call_and_reconnects_after_it_dies() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/mcp");
    let server = Arc::new(Mutex::new(None::<tokio::task::JoinHandle<anyhow::Result<()>>>));
    let starts = Arc::new(Mutex::new(0));
    let data = tempfile::tempdir().unwrap();
    let (running, count, dir) = (server.clone(), starts.clone(), data.path().to_path_buf());
    let start = move || {
        *count.lock().unwrap() += 1;
        let core = Core::with_secrets(Arc::new(|_, _| {}), dir.clone(), "colab-app-tests");
        *running.lock().unwrap() = Some(tokio::spawn(colab_server::mcp::serve(core, port)));
        Ok(())
    };
    let list = CallToolRequestParams::new("list_notebooks");

    let refusing = bridged(url.clone(), || Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no colab-server binary"))).await;
    let refusing = ClientConfig::default().serve(tokio::io::split(refusing)).await.unwrap();
    let refused = refusing.call_tool(list.clone()).await.unwrap_err().to_string();
    assert!(refused.contains(colab_server::bridge::NOT_RUNNING) && refused.contains("no colab-server binary"), "{refused}");

    let client = ClientConfig::default().serve(tokio::io::split(bridged(url.clone(), start).await)).await.unwrap();
    let offered = client.list_all_tools().await.unwrap();
    assert_eq!(*starts.lock().unwrap(), 0);
    assert_eq!(client.call_tool(list.clone()).await.unwrap().is_error, Some(false));
    assert_eq!(*starts.lock().unwrap(), 1);

    let direct = ClientConfig::default().serve(StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(url.clone()))).await.unwrap();
    assert_eq!(serde_json::to_value(client.peer_info()).unwrap(), serde_json::to_value(direct.peer_info()).unwrap());
    assert_eq!(offered, direct.list_all_tools().await.unwrap());
    assert_eq!(client.list_all_tools().await.unwrap(), offered);
    assert_eq!(*starts.lock().unwrap(), 1, "the bridge started a second server while the first was up");

    let dead = server.lock().unwrap().take().unwrap();
    dead.abort();
    let _ = dead.await;
    assert_eq!(client.call_tool(list).await.unwrap().is_error, Some(false), "the bridge did not start the server again after it died");
    assert_eq!(*starts.lock().unwrap(), 2);
}

async fn two_first_calls(url: String, start: impl Fn() -> std::io::Result<()> + Send + Sync + 'static) -> impl AsyncFnMut() -> Value {
    let (reading, mut writing) = tokio::io::split(bridged(url, start).await);
    for message in [
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "claude-code", "version": "2.1.0"}}}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "run_cell"}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "list_notebooks"}}),
    ] {
        writing.write_all(format!("{message}\n").as_bytes()).await.unwrap();
    }
    let mut replies = BufReader::new(reading).lines();
    let mut next = async move || {
        let _open = &writing;
        serde_json::from_str::<Value>(&tokio::time::timeout(Duration::from_secs(10), replies.next_line()).await.expect("no reply").unwrap().unwrap()).unwrap()
    };
    assert_eq!(next().await["id"], 0);
    next
}

async fn slow_cell_server(axum::Json(message): axum::Json<Value>) -> axum::response::Response {
    use axum::response::IntoResponse;
    if message["id"].is_null() {
        return axum::http::StatusCode::ACCEPTED.into_response();
    }
    if message["params"]["name"] == "run_cell" {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    ([("mcp-session-id", "session")], axum::Json(json!({"jsonrpc": "2.0", "id": message["id"], "result": {}}))).into_response()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_running_cell_that_started_the_server_does_not_hold_back_another_call() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let start = move || {
        std::thread::sleep(Duration::from_millis(500));
        let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let app = axum::Router::new().route("/mcp", axum::routing::post(slow_cell_server));
        tokio::spawn(async move { axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), app).await.unwrap() });
        Ok(())
    };
    let mut next = two_first_calls(format!("http://127.0.0.1:{port}/mcp"), start).await;
    assert_eq!(next().await, json!({"jsonrpc": "2.0", "id": 2, "result": {}}));
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_waiting_on_a_failed_start_share_its_error_instead_of_starting_again() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let starts = Arc::new(Mutex::new(0));
    let count = starts.clone();
    let start = move || {
        *count.lock().unwrap() += 1;
        std::thread::sleep(Duration::from_millis(500));
        Err(std::io::Error::other("no colab-server binary"))
    };
    let mut next = two_first_calls(format!("http://127.0.0.1:{port}/mcp"), start).await;
    for _ in 0..2 {
        let reply = next().await;
        assert!(reply["error"]["message"].as_str().unwrap().contains("no colab-server binary"), "{reply}");
    }
    assert_eq!(*starts.lock().unwrap(), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs a cell for five and a half minutes"]
async fn run_cell_longer_than_five_quiet_minutes_still_returns_its_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.ipynb");
    let cell = json!({"cell_type": "code", "id": "train", "metadata": {}, "execution_count": null, "outputs": [], "source": "import time\ntime.sleep(330)\nprint('trained')"});
    std::fs::write(&path, json!({"nbformat": 4, "nbformat_minor": 5, "metadata": {"kernelspec": {"name": "python3"}}, "cells": [cell]}).to_string()).unwrap();
    let core = Core::with_secrets(Arc::new(|_: &str, _: Value| {}), dirs::data_dir().unwrap().join("dev.colab-app"), "colab-app-tests");
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    tokio::spawn(colab_server::mcp::serve(core, port));
    while tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let client = ClientConfig::default().serve(StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{port}/mcp")))).await.unwrap();
    let call = async |name: &'static str, args: Value| {
        let r = client.call_tool(CallToolRequestParams::new(name).with_arguments(args.as_object().cloned().unwrap())).await.unwrap();
        serde_json::to_value(r).unwrap()["content"][0]["text"].as_str().unwrap_or_default().to_string()
    };
    let p = call("open_notebook", json!({"path": path})).await;
    call("connect_kernel", json!({"path": p, "runtime": "local"})).await;
    let started = Instant::now();
    let out = tokio::time::timeout(Duration::from_secs(420), call("run_cell", json!({"path": p, "cell_id": "train"}))).await.expect("run_cell never returned");
    assert_eq!(out, "trained");
    assert!(started.elapsed() >= Duration::from_secs(330));
}
