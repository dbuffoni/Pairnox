#!/usr/bin/env bash
# Pictures of the Qt window's screens in the dark and the light theme, at a
# normal and a narrow size, to check layouts without a desktop (also works in
# a cloud session: Qt's offscreen platform needs no display).
#
#   [PNXR_STRICT=1] scripts/qt-screenshots.sh [OUT_DIR]   (default: target/qt-screenshots)
#
# Needs a built pnxr-gui (cargo build -p pnxr-gui). The dark theme uses the
# Material style, which honours PNXR_TEST_PALETTE; widgets look different from
# the system style, so judge layout, clipping and keys, not widget details.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:-$root/target/qt-screenshots}"
gui="${PNXR_GUI:-$root/target/debug/pnxr-gui}"
mkdir -p "$out"
warned=0
home="$(mktemp -d)"; chmod 700 "$home"; trap 'rm -rf "$home"' EXIT
mkdir -p "$home/left/docs" "$home/right" "$home/cfg" "$home/data"
echo hi > "$home/left/notes.txt"; echo x > "$home/right/a.md"

shot() { # NAME THEME SIZE KEYS
  local env=(HOME="$home" PNXR_CONFIG_DIR="$home/cfg" PNXR_DATA_DIR="$home/data"
             XDG_RUNTIME_DIR="$home" QT_QPA_PLATFORM=offscreen PNXR_TEST_PALETTE="$2")
  [ "$2" = dark ] && env+=(QT_QUICK_CONTROLS_STYLE=Material QT_QUICK_CONTROLS_MATERIAL_THEME=Dark)
  env "${env[@]}" "$gui" --self-test --size="$3" --keys="$4" \
    --screenshot="$out/$1-$2-$3.png" "$home/left" "$home/right" >/dev/null 2>"$out/$1-$2-$3.log"
  if grep -q 'qrc:/' "$out/$1-$2-$3.log"; then
    echo "QML warnings in $1-$2-$3" >&2
    warned=1
  fi
}
for theme in dark light; do
  for size in 1280x800 700x440; do
    shot panels $theme $size "Down"
    shot quick-view $theme $size "Down Ctrl+Q"
    shot commands $theme $size "F9"
    shot help $theme $size "F1"
    shot search $theme $size "Ctrl+F2"
    shot multi-rename $theme $size "Down Insert Down Insert Shift+F2"
    shot pack $theme $size "Down Shift+F5"
    shot connection $theme $size "Shift+F1 End Enter"
    shot plugins $theme $size "F9 p l u g i n s Enter Enter"
    shot scripts-new $theme $size "F9 s c r i p t s Enter Ctrl+N"
    shot select-mask $theme $size "+"
    shot settings-find $theme $size "Ctrl+, f o n t"
    shot viewer $theme $size "Down Down F3"
    shot properties $theme $size "Down Down Ctrl+E"
    shot copy $theme $size "Down Down F5"
  done
done
echo "pictures in $out"
# PNXR_STRICT=1 (CI): QML warnings fail the run.
[ "$warned" = 0 ] || [ -z "${PNXR_STRICT:-}" ] || exit 1
