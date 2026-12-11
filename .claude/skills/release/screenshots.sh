#!/usr/bin/env bash
set -euo pipefail
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
here="$root/.claude/skills/release/screenshots"
work=$(mktemp -d)
trap 'kill ${vite:-} 2>/dev/null; rm -rf "$work"' EXIT

[ -d "$root/ui/node_modules" ] || npm --prefix "$root/ui" ci
npm --prefix "$work" install --silent --no-audit --no-fund playwright@1.57.0 sharp@0.34.5
(cd "$work" && npx playwright install chromium-headless-shell)
port=$(node -e "const s = require('net').createServer().listen(0, () => (console.log(s.address().port), s.close()))")
(cd "$root/ui" && exec node_modules/.bin/vite --host 127.0.0.1 --port "$port" --strictPort > "$work/vite.log" 2>&1) & vite=$!
uv run -q --with torch --with matplotlib python "$here/notebook.py" "$work/cells.json"
until curl -sf "http://127.0.0.1:$port/" > /dev/null; do sleep 0.2; done

node "$here/shoot.mjs" "$work" "http://127.0.0.1:$port" "$work/cells.json" "$work"
cp "$work/notebook.png" "$root/.github/screenshot.png"
cp "$work/notebook.png" "$root/docs/src/images/screenshot.png"
cp "$work/agent.png" "$root/.github/agent.png"
cp "$work/settings.png" "$root/docs/src/images/settings.png"
cp "$work/themes.png" "$root/docs/src/images/themes.png"
ls -l "$root/.github/screenshot.png" "$root/.github/agent.png" "$root/docs/src/images/screenshot.png" "$root/docs/src/images/settings.png" "$root/docs/src/images/themes.png"
