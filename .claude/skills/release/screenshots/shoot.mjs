import { readFileSync } from 'node:fs'

const [playwright, base, cellsFile, out] = process.argv.slice(2)
const { chromium } = await import(`${playwright}/node_modules/playwright/index.mjs`)
const { default: sharp } = await import(`${playwright}/node_modules/sharp/lib/index.js`)
const font = (w) => `url(data:font/woff2;base64,${readFileSync(new URL(`../../../../ui/node_modules/@fontsource/jetbrains-mono/files/jetbrains-mono-latin-${w}-normal.woff2`, import.meta.url)).toString('base64')})`
const css = readFileSync(new URL('frame.css', import.meta.url), 'utf8').replace('FONT400', font(400)).replace('FONT600', font(600))
const cells = JSON.parse(readFileSync(cellsFile, 'utf8'))
const loss = cells[1].outputs[0].text.match(/final loss (\S+)/)[1]
const port = new URL(base).port
const notebook = (host) => `http://${host}.localhost:${port}/?path=/Users/me/notebooks/scratch.ipynb`
const lights = '<div class="lights"><i></i><i></i><i></i></div>'
const win = (style, src, scheme = 'dark') => `<div class="win" style="${style}">${lights}<iframe src="${src}" style="color-scheme:${scheme}"></iframe></div>`

const patches = [
  [/let cells = [^\n]+/, `let cells = ${JSON.stringify(cells)}`],
  [/let started = [^\n]+/, `choice = { kind: 'local' }; let started = true`],
  [/const outputs([^=\n]*)= \[\]/, 'const outputs$1= (window.__outputs = [])'],
  [/const statuses([^=\n]*)= \[\]/, 'const statuses$1= (window.__statuses = [])'],
]
async function mock(route) {
  const response = await route.fetch()
  let body = await response.text()
  for (const [from, to] of patches) {
    if (!from.test(body)) throw new Error(`mock.ts no longer matches ${from}`)
    body = body.replace(from, to)
  }
  await route.fulfill({ response, body })
}

const browser = await chromium.launch({ args: ['--host-resolver-rules=MAP *.localhost 127.0.0.1'] })

async function scene(width, html, themes, ready) {
  const ctx = await browser.newContext({ viewport: { width, height: 1800 }, deviceScaleFactor: 2 })
  await ctx.route(/\/src\/lib\/mock\.ts/, mock)
  await ctx.addInitScript((themes) => {
    const t = themes[location.hostname.split('.')[0]]
    if (t) localStorage.setItem('settings', JSON.stringify({ glass: true, ...t }))
  }, themes)
  const page = await ctx.newPage()
  page.on('console', (m) => m.type() === 'error' && console.error(m.text()))
  await page.setContent(`<!doctype html><meta charset="utf-8"><style>${css}</style><div class="desk" style="width:${width}px;height:1800px">${html}</div>`)
  const frames = page.frames().slice(1)
  for (const f of frames) {
    await f.waitForSelector(ready)
    await f.addStyleTag({ content: '.scroller { padding-bottom: 0 !important; } ::-webkit-scrollbar { display: none; }' })
    await f.evaluate(() => {
      document.documentElement.classList.add('glass')
      document.querySelector('.titlebar, .settings').classList.add('traffic')
      const img = document.querySelector('.outputs img')
      if (img) img.style.width = img.naturalWidth / 2 + 'px'
    })
    await f.evaluate(() => document.fonts.ready)
  }
  await page.evaluate(() => document.fonts.ready)
  return { page, frames }
}

async function fit(page, frame, selector, extra) {
  const inner = await frame.evaluate(([s, extra]) => {
    const el = document.querySelector(s)
    return el.getBoundingClientRect().top + el.offsetHeight + extra
  }, [selector, extra])
  await page.evaluate((h) => {
    const app = document.querySelector('.win:last-child')
    app.style.height = h + 'px'
    const desk = document.querySelector('.desk')
    desk.style.height = Math.max(...[...document.querySelectorAll('.win')].map((w) => w.offsetTop + w.offsetHeight)) + 64 + 'px'
  }, inner)
  await page.waitForTimeout(500)
}

async function save(page, name) {
  await page.mouse.move(1, 1)
  await page.waitForTimeout(300)
  const png = await page.locator('.desk').screenshot({ omitBackground: true })
  await sharp(png).png({ palette: true, quality: 100, effort: 10, dither: 1, compressionLevel: 9 }).toFile(`${out}/${name}.png`)
  await page.context().close()
}

async function select(frame, id) {
  await frame.evaluate((id) => document.querySelector(`[data-cell-id="${id}"]`).dispatchEvent(new MouseEvent('mousedown', { bubbles: true })), id)
}

{
  const { page, frames } = await scene(1320, win('left:60px;top:56px;width:1200px;height:900px', notebook('hero')), { hero: { theme: 'default' } }, '.outputs img')
  await select(frames[0], 'c2')
  await fit(page, frames[0], '[data-cell-id="c2"]', 24)
  await save(page, 'notebook')
}

{
  const call = (done, name, args, result) => `<div><span class="${done ? 'ok' : 'dim'}">⏺</span> <span class="b">colab - ${name} (MCP)</span>(${args})</div><div class="dim">  ⎿  ${result}</div><div class="gap"></div>`
  const term = `<div class="win term" style="left:40px;top:40px;width:700px;height:540px">${lights}<div class="bar">claude</div><div class="body">`
    + `<div><span class="dim">&gt;</span> <span class="user">train it on my Mac's GPU and plot the loss</span></div><div class="gap"></div>`
    + call(true, 'open_notebook', 'path: "~/nb/scratch.ipynb"', 'opened scratch.ipynb, 1 cell')
    + call(true, 'connect_kernel', 'runtime: "local"', 'mac-work MPS idle')
    + call(true, 'insert_cell', 'source: "net = torch.nn…"', '7c1e04b9')
    + call(true, 'run_cell', 'cell_id: "7c1e04b9"', `trained on mps:0, final loss ${loss}`)
    + call(true, 'insert_cell', 'source: "plt.style.use(…"', 'd20a6f3e')
    + call(false, 'run_cell', 'cell_id: "d20a6f3e"', 'Running…')
    + `<div><span class="or">✻ Plotting…</span> <span class="dim">(9s · esc to interrupt)</span></div></div>`
    + `<div class="prompt"><span class="dim">&gt;</span> <span class="cur"></span></div><div class="hint dim">? for shortcuts</div></div>`
  const { page, frames } = await scene(1760, term + win('left:500px;top:112px;width:1220px;height:800px', notebook('agent')), { agent: { theme: 'default' } }, '.outputs img')
  const [f] = frames
  const emit = (running) => f.evaluate((running) => {
    const path = new URLSearchParams(location.search).get('path')
    window.__outputs.forEach((cb) => cb({ path, cell_id: 'c2', outputs: [], execution_count: null, execution: running ? { 'iopub.status.busy': new Date(Date.now() - 300).toISOString() } : null, running }))
    if (running) window.__statuses.forEach((cb) => cb({ path, status: 'busy', choice: { kind: 'local' } }))
  }, running)
  await emit(false)
  await select(f, 'c2')
  await page.waitForTimeout(400)
  await fit(page, f, '[data-cell-id="c2"]', 24)
  await emit(true)
  await save(page, 'agent')
}

{
  const { page, frames } = await scene(1000, win('left:60px;top:56px;width:880px;height:640px', `http://settings.localhost:${port}/?view=settings&section=appearance`), { settings: { theme: 'default' } }, '.theme')
  await fit(page, frames[0], '.card.padded', 14)
  await save(page, 'settings')
}

{
  const picks = [['default', 'dark'], ['github-light', 'light'], ['midnight', 'dark'], ['tokyo-night', 'dark'], ['catppuccin-latte', 'light'], ['gruvbox-dark', 'dark']]
  const names = { default: 'Default', 'github-light': 'GitHub Light', midnight: 'Midnight', 'tokyo-night': 'Tokyo Night', 'catppuccin-latte': 'Catppuccin Latte', 'gruvbox-dark': 'Gruvbox Dark' }
  const [w, h, zoom, gap] = [1200, 640, 0.5, 40]
  const html = picks.map(([id, scheme], i) => `<div class="cellbox" style="left:${56 + (i % 3) * (w * zoom + gap)}px;top:${56 + Math.floor(i / 3) * (h * zoom + 72)}px"><div style="zoom:${zoom}">${win(`width:${w}px;height:${h}px`, notebook(id), scheme)}</div><div class="label">${names[id]}</div></div>`).join('')
  const themes = Object.fromEntries(picks.map(([id, scheme]) => [id, scheme === 'light' ? { appearance: 'light', lightTheme: id } : { appearance: 'dark', theme: id }]))
  const width = Math.round(2 * 56 + 3 * w * zoom + 2 * gap)
  const { page, frames } = await scene(width, html, themes, '.outputs img')
  for (const f of frames) await select(f, 'c1')
  await page.evaluate(() => (document.querySelector('.desk').style.height = Math.max(...[...document.querySelectorAll('.cellbox')].map((c) => c.offsetTop + c.offsetHeight)) + 44 + 'px'))
  await save(page, 'themes')
}

await browser.close()
