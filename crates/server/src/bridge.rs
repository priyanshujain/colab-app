use rmcp::model::InitializeRequestParams;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

pub const NOT_RUNNING: &str = "The Colab Notebook server is not running and did not start. Check server.log in the app data folder, or run `colab-server run`, then retry.";

struct Upstream {
    client: reqwest::Client,
    url: String,
    session: Mutex<Option<String>>,
    initialize: Mutex<Option<String>>,
    start: Box<dyn Fn() -> std::io::Result<()> + Send + Sync>,
    starting: Mutex<String>,
    failed_starts: AtomicUsize,
}

enum Failure {
    Down,
    SessionGone,
    Other(String),
}

impl Upstream {
    async fn post(&self, body: &str, session: Option<String>) -> Result<(Vec<String>, Option<String>), Failure> {
        let mut req = self.client.post(&self.url).header("content-type", "application/json").header("accept", "application/json, text/event-stream").body(body.to_string());
        if let Some(id) = &session {
            req = req.header("mcp-session-id", id);
        }
        let res = req.send().await.map_err(|e| if e.is_connect() { Failure::Down } else { Failure::Other(e.to_string()) })?;
        if res.status() == reqwest::StatusCode::NOT_FOUND && session.is_some() {
            return Err(Failure::SessionGone);
        }
        let new_session = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
        let sse = res.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("text/event-stream"));
        let status = res.status();
        let text = res.text().await.map_err(|e| Failure::Other(e.to_string()))?;
        if !status.is_success() {
            return Err(Failure::Other(format!("HTTP {status}: {text}")));
        }
        let messages = if sse { events(&text) } else { Some(text).filter(|t| !t.trim().is_empty()).into_iter().collect() };
        Ok((messages, new_session))
    }

    async fn connected(&self) -> bool {
        self.session.lock().await.is_some()
    }

    async fn connect(&self, stale: Option<String>) -> Result<(), Failure> {
        let mut session = self.session.lock().await;
        if *session != stale {
            return Ok(());
        }
        let init = self.initialize.lock().await.clone().ok_or_else(|| Failure::Other("the client sent no initialize request".into()))?;
        let (replies, fresh) = self.post(&init, None).await?;
        if fresh.is_none() {
            return Err(Failure::Other(format!("the server opened no session: {}", replies.join(" "))));
        }
        self.post(INITIALIZED, fresh.clone()).await?;
        *session = fresh;
        Ok(())
    }

    async fn forward(&self, line: &str) -> Result<Vec<String>, Failure> {
        if !self.connected().await {
            self.connect(None).await?;
        }
        let session = self.session.lock().await.clone();
        match self.post(line, session.clone()).await {
            Err(Failure::SessionGone) => {
                self.connect(session).await?;
                let session = self.session.lock().await.clone();
                self.post(line, session).await.map(|r| r.0)
            }
            result => result.map(|r| r.0),
        }
    }

    async fn send(&self, line: &str) -> Result<Vec<String>, Failure> {
        let stale = self.session.lock().await.clone();
        let failed_before = self.failed_starts.load(Ordering::SeqCst);
        let result = self.forward(line).await;
        if !matches!(result, Err(Failure::Down)) {
            return result;
        }
        let mut failure = self.starting.lock().await;
        if self.failed_starts.load(Ordering::SeqCst) != failed_before {
            return Err(Failure::Other(failure.clone()));
        }
        if let Err(e) = self.start_and_connect(stale).await {
            *failure = e.to_string();
            self.failed_starts.fetch_add(1, Ordering::SeqCst);
            return Err(e);
        }
        drop(failure);
        self.forward(line).await
    }

    async fn start_and_connect(&self, stale: Option<String>) -> Result<(), Failure> {
        let result = self.connect(stale.clone()).await;
        if !matches!(result, Err(Failure::Down)) {
            return result;
        }
        (self.start)().map_err(|e| Failure::Other(format!("{NOT_RUNNING} Starting it failed: {e}")))?;
        for _ in 0..150 {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let result = self.connect(stale.clone()).await;
            if !matches!(result, Err(Failure::Down)) {
                return result;
            }
        }
        Err(Failure::Down)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failure::Down | Failure::SessionGone => out.write_str(NOT_RUNNING),
            Failure::Other(e) => out.write_str(e),
        }
    }
}

fn events(text: &str) -> Vec<String> {
    text.split("\n\n").filter_map(|event| {
        let data: Vec<&str> = event.lines().filter_map(|l| l.strip_prefix("data:")).map(|d| d.strip_prefix(' ').unwrap_or(d)).collect();
        Some(data.join("\n")).filter(|d| !d.trim().is_empty())
    }).collect()
}

fn initialized(params: &Value) -> Result<Value, (i32, String)> {
    let request: InitializeRequestParams = serde_json::from_value(params.clone()).map_err(|e| (-32602, format!("invalid initialize params: {e}")))?;
    let result = crate::mcp::initialize(&request).map_err(|e| (e.code.0, e.message.into_owned()))?;
    serde_json::to_value(result).map_err(|e| (-32603, e.to_string()))
}

pub async fn bridge(url: &str, start: impl Fn() -> std::io::Result<()> + Send + Sync + 'static, input: impl AsyncRead + Unpin, output: impl AsyncWrite + Unpin + Send + 'static) -> anyhow::Result<()> {
    let client = reqwest::Client::builder().pool_max_idle_per_host(0).build()?;
    let upstream = Arc::new(Upstream { client, url: url.into(), session: Mutex::new(None), initialize: Mutex::new(None), start: Box::new(start), starting: Mutex::default(), failed_starts: AtomicUsize::new(0) });
    let output = Arc::new(Mutex::new(output));
    let mut lines = BufReader::new(input).lines();
    let mut tasks = tokio::task::JoinSet::new();
    while let Some(line) = lines.next_line().await? {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let id = message.get("id").cloned();
        let method = message["method"].as_str().unwrap_or_default();
        let answered = match method {
            "initialize" => {
                *upstream.initialize.lock().await = Some(line.clone());
                Some(initialized(&message["params"]))
            }
            "server/discover" => Some(Err((-32601, "Method not found".into()))),
            "ping" => Some(Ok(json!({}))),
            "tools/list" if !upstream.connected().await => Some(Ok(json!({"tools": crate::mcp::tools()}))),
            _ => None,
        };
        if let (Some(answer), Some(id)) = (answered, &id) {
            let reply = match answer {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
            };
            let mut out = output.lock().await;
            out.write_all(format!("{reply}\n").as_bytes()).await?;
            out.flush().await?;
            continue;
        }
        if id.is_none() && (method == "notifications/initialized" || !upstream.connected().await) {
            continue;
        }
        let (upstream, output) = (upstream.clone(), output.clone());
        tasks.spawn(async move {
            let replies = match (&id, if id.is_some() { upstream.send(&line).await } else { upstream.forward(&line).await }) {
                (_, Ok(replies)) => replies,
                (None, Err(_)) => vec![],
                (Some(id), Err(failure)) => {
                    vec![json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": failure.to_string()}}).to_string()]
                }
            };
            let mut out = output.lock().await;
            for reply in replies {
                let _ = out.write_all(format!("{reply}\n").as_bytes()).await;
            }
            let _ = out.flush().await;
        });
    }
    while tasks.join_next().await.is_some() {}
    Ok(())
}

pub fn run(server: &'static [&'static str]) {
    let url = format!("http://127.0.0.1:{}/mcp", crate::mcp::PORT);
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    if let Err(e) = runtime.block_on(bridge(&url, move || crate::spawn(server), tokio::io::stdin(), tokio::io::stdout())) {
        eprintln!("colab mcp bridge: {e:#}");
        std::process::exit(1);
    }
}
