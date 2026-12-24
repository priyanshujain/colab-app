set -eu
source="$1"
identity="$2"
app="$3"
state="${XDG_STATE_HOME:-$HOME/.local/state}/colab-notebook"
stamp="$state/app-source"

[ ! -e "$app.new" ] || chmod -R u+w "$app.new"
rm -rf "$app.new"

if [ -d "$app" ] && [ "$(cat "$stamp" 2>/dev/null)" = "$source $identity" ]; then
  rm -rf "$app.old"
  exit 0
fi

mkdir -p "$(dirname "$app")" "$state"
cp -R "$source/Applications/Colab Notebook.app" "$app.new"
chmod -R u+w "$app.new"
/usr/bin/codesign --force --options runtime --identifier dev.colab-app --sign "$identity" "$app.new"
/usr/bin/codesign --verify --deep --strict "$app.new"
rm -f "$stamp"
if [ -e "$app" ]; then
  rm -rf "$app.old"
  mv "$app" "$app.old"
fi
mv "$app.new" "$app"
echo "$source $identity" > "$stamp"
rm -rf "$app.old"
