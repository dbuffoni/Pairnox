#!/usr/bin/env bash
# The pictures of the web site (https://github.com/dbuffoni/PairnoxWebSite):
# the window on a made-up home (scripts/demo-tree.sh), never on real files,
# with a fake AI (scripts/fake-ai.py) so the helpers show a filled form.
#
#   scripts/site-screenshots.sh OUT_DIR      needs a built pnxr-gui and pnxr
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:?usage: site-screenshots.sh OUT_DIR}"
gui="${PNXR_GUI:-$root/target/debug/pnxr-gui}"
mkdir -p "$out"
demo="$(mktemp -d)"
port=$((20000 + RANDOM % 20000))
python3 "$root/scripts/fake-ai.py" "$port" & fake=$!
trap 'kill $fake 2>/dev/null; rm -rf "$demo"' EXIT
"$root/scripts/demo-tree.sh" "$demo"
home="$demo/home"
mkdir -p "$demo/config" "$demo/data/plugins/tidy-photos"
cat > "$demo/data/plugins/tidy-photos/plugin.json" <<'JSON'
{ "name": "tidy-photos", "version": "1.2.0", "description": "Sorts pictures into folders",
  "commands": [{ "id": "tidy", "title": "Tidy photos", "short": "Tidy" }],
  "permissions": { "read": ["$PANEL"], "write": ["$PANEL"] } }
JSON
cat > "$demo/data/plugins/tidy-photos/main.rhai" <<'RHAI'
if confirm("Sort the pictures of this folder into folders?") {
  let by = pick("Group the pictures by", ["Year", "Month", "Type"]);
  let v = form(#{ title: "Tidy photos", fields: [
    #{ name: "target", type: "text", label: "Folder for the result", value: "Sorted" },
    #{ name: "dry", type: "checkbox", label: "Preview only", value: true },
  ] });
  alert(`Ready: pictures by ${by}`);
}
RHAI
cat > "$demo/config/config.toml" <<TOML
[[connections]]
name = "nas"
uri = "sftp://anna@nas.lan/srv/media"

[[connections]]
name = "photos"
uri = "s3://family-photos/"

[[connections]]
name = "office"
uri = "smb://fileserver/projects"

[[connections]]
name = "site backup"
uri = "zip://$home/Downloads/site-backup.zip!/"
TOML
for p in image-duplicates random-file sort-by-type; do
  HOME="$home" PNXR_CONFIG_DIR="$demo/config" PNXR_DATA_DIR="$demo/data" "${PNXR_BIN:-$root/target/debug/pnxr}" plugin install "$root/plugins/$p" >/dev/null 2>&1
done
export HOME="$home" PNXR_CONFIG_DIR="$demo/config" PNXR_DATA_DIR="$demo/data" XDG_RUNTIME_DIR="$demo" \
  QT_QPA_PLATFORM=offscreen PNXR_AI_URL="http://127.0.0.1:$port" ANTHROPIC_API_KEY=demo
left="$home/Projects"; right="$home/Pictures"
size=1280x800
shot() { # NAME THEME KEYS [LEFT [RIGHT]]
  local name="$1" theme="$2" keys="$3" l="${4:-$left}" r="${5:-$right}"
  local env=()   # light: the real look of the window (the default style)
  [ "$theme" = dark ] && env+=(PNXR_TEST_PALETTE=dark QT_QUICK_CONTROLS_STYLE=Material QT_QUICK_CONTROLS_MATERIAL_THEME=Dark)
  env "${env[@]}" "$gui" --self-test --size="$size" --keys="$keys" --screenshot="$out/$name.png" "$l" "$r" >/dev/null 2>&1 || true
  echo "$out/$name.png"
}
docs="$home/Documents"; models="$home/Projects/models"; photos="$home/Pictures/2026"
# tidy-photos is the last plugin before "Browse and install plugins...".
tidy="Ctrl+X End Up Enter"
shot plugins-list light "Ctrl+X"
shot plugin-allow-dark dark "$tidy" "$photos" "$left"
shot plugin-allowed-dark dark "$tidy Enter" "$photos" "$left"
shot plugin-pick-dark dark "$tidy Enter Enter" "$photos" "$left"
shot plugin-form-light light "$tidy Enter Enter Enter" "$photos" "$left"
shot plugins-window light "Ctrl+X End Enter"
shot connection-sftp light "Shift+F1 End Enter s f t p : / / a n n a @ n a s . l a n / s r v / m e d i a"
shot copy-light light "Down Insert Down Insert F5"
shot viewer-markdown light "Down F3" "$home/Projects/notes"
shot viewer-model light "Down F3" "$models"
shot quick-view-light light "Down Ctrl+Q" "$home/Projects/notes"
shot multi-rename-light light "Down Insert Insert Insert Shift+F2 Ctrl+A d a t e Enter" "$photos"
shot search-light light "Ctrl+F2"
shot search-ai-light light "Ctrl+F2 Ctrl+A"
shot search-ai-filled-light light "Ctrl+F2 Ctrl+A p h o t o s Enter"
shot gui-panels light "Down Down"
shot gui-settings light "Ctrl+,"
