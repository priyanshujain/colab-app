import base64, contextlib, datetime as dt, io, json, sys, time

import matplotlib
import torch

matplotlib.use("Agg")
torch.manual_seed(0)

cells = [
    '''import torch
import matplotlib.pyplot as plt

dev = torch.device("mps")
x = torch.linspace(-3, 3, 256, device=dev)[:, None]
y = torch.sin(2 * x) + 0.1 * torch.randn_like(x)''',
    '''net = torch.nn.Sequential(
    torch.nn.Linear(1, 64), torch.nn.Tanh(),
    torch.nn.Linear(64, 64), torch.nn.Tanh(),
    torch.nn.Linear(64, 1),
).to(dev)
opt = torch.optim.Adam(net.parameters(), lr=3e-3)
losses = []
for step in range(1500):
    loss = (net(x) - y).pow(2).mean()
    opt.zero_grad()
    loss.backward()
    opt.step()
    losses.append(loss.item())
print(f"trained on {x.device}, final loss {losses[-1]:.5f}")''',
    '''plt.style.use("dark_background")
plt.rc("figure", facecolor="none")
plt.rc("axes", facecolor="none")
fig, (a, b) = plt.subplots(1, 2, figsize=(10, 2.6))
a.plot(x.cpu(), y.cpu(), ".", ms=3, color="#8a919e")
a.plot(x.cpu(), net(x).detach().cpu(), color="#5ea1ff")
b.semilogy(losses, color="#5ea1ff")
a.set_xlabel("x")
b.set_xlabel("step")''',
]

ns, out = {}, []
clock = dt.datetime(2026, 11, 26, 10, 42, 7, tzinfo=dt.timezone.utc)
stamp = lambda t: t.isoformat().replace("+00:00", "Z")
for i, src in enumerate(cells):
    buf, start = io.StringIO(), time.time()
    with contextlib.redirect_stdout(buf):
        exec(src, ns)
    outputs = [{"output_type": "stream", "name": "stdout", "text": buf.getvalue()}] if buf.getvalue() else []
    if "fig" in ns:
        png = io.BytesIO()
        ns.pop("fig").savefig(png, format="png", dpi=200, bbox_inches="tight")
        outputs.append({"output_type": "display_data", "data": {"image/png": base64.b64encode(png.getvalue()).decode()}, "metadata": {}})
    end = clock + dt.timedelta(seconds=time.time() - start)
    timing = {"iopub.status.busy": stamp(clock), "iopub.execute_input": stamp(clock), "shell.execute_reply": stamp(end), "iopub.status.idle": stamp(end)}
    out.append({"id": f"c{i}", "cell_type": "code", "source": src, "execution_count": i + 1, "outputs": outputs, "metadata": {"execution": timing}})
    clock = end + dt.timedelta(seconds=20)
json.dump(out, open(sys.argv[1], "w"))
