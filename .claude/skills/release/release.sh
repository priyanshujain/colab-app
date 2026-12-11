#!/usr/bin/env bash
set -euo pipefail
root=$(git rev-parse --show-toplevel)
cd "$root"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
set -a; source ~/.margin-signing/AuthKey.env; set +a
export APPLE_API_KEY="$APPLE_API_KEY_ID" APPLE_API_KEY_PATH="$HOME/.margin-signing/AuthKey.p8"
export APPLE_SIGNING_IDENTITY="Developer ID Application: Priyanshu Jain (TQV87WLXK3)"
npm --prefix ui install
(cd src-tauri && ../ui/node_modules/.bin/tauri build --bundles app)
app="target/release/bundle/macos/Colab Notebook.app"
dmg="target/release/bundle/dmg/Colab-Notebook-$version-aarch64.dmg"
mkdir -p "$(dirname "$dmg")"
hdiutil create -volname "Colab Notebook" -srcfolder "$app" -ov -format UDZO "$dmg" 2>/dev/null
codesign --sign "$APPLE_SIGNING_IDENTITY" --timestamp "$dmg"
xcrun notarytool submit "$dmg" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER" --wait
xcrun stapler staple "$dmg"
spctl -a -v "$app"
spctl -a -t open --context context:primary-signature -v "$dmg"
echo "$dmg"
