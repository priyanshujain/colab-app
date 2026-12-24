set -eu
source="$1"
identity="$2"
app="$3"
state="${XDG_STATE_HOME:-$HOME/.local/state}/colab-notebook"
stamp="$state/app-source"

[ -d "$app" ] && [ "$(cat "$stamp" 2>/dev/null)" = "$source $identity" ] && exit 0

mkdir -p "$(dirname "$app")" "$state"
rm -rf "$app.new"
cp -R "$source/Applications/Colab Notebook.app" "$app.new"
chmod -R u+w "$app.new"
/usr/bin/codesign --force --options runtime --identifier dev.colab-app --sign "$identity" "$app.new"
/usr/bin/codesign --verify --deep --strict "$app.new"
rm -rf "$app"
mv "$app.new" "$app"
echo "$source $identity" > "$stamp"
