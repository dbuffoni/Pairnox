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
# A TIFF (a format only a Qt plugin reads) for the picture viewer, 0.9.8.
if command -v python3 >/dev/null 2>&1; then
python3 - "$home/left/pic.tif" <<'PY'
import struct, sys
w = h = 16
pixels = bytes(v for y in range(h) for x in range(w) for v in (x * 16, y * 16, 128))
entries = [(256, 3, 1, w), (257, 3, 1, h), (258, 3, 3, 0), (259, 3, 1, 1), (262, 3, 1, 2),
           (273, 4, 1, 0), (277, 3, 1, 3), (278, 3, 1, h), (279, 4, 1, len(pixels))]
ifd_at = 8 + len(pixels) + 6
bits_at = 8 + len(pixels)
out = b"II*\0" + struct.pack("<I", ifd_at) + pixels + struct.pack("<HHH", 8, 8, 8)
fixed = []
for tag, kind, count, value in entries:
    if tag == 258:
        value = bits_at
    if tag == 273:
        value = 8
    fixed.append(struct.pack("<HHII", tag, kind, count, value) if kind == 4 or tag == 258
                 else struct.pack("<HHIHH", tag, kind, count, value, 0))
out += struct.pack("<H", len(fixed)) + b"".join(fixed) + struct.pack("<I", 0)
open(sys.argv[1], "wb").write(out)
PY
fi

# 0.9.9: a long text to select in the viewer, a video file (not a real one) for the quick
# view, and settings folders for it: without ffmpeg, with a stand-in ffmpeg that prints a
# picture (not on Windows, which cannot run a shell script), and with the number keys on.
# The names sort after the others, so the cursor positions of the shots above stay.
for n in $(seq 1 60); do echo "line $n of the long text, with some words to select"; done > "$home/left/zz-long.txt"
echo "not a video" > "$home/left/zz-clip.mpg"
mkdir -p "$home/cfg-noffmpeg" "$home/cfg-ffmpeg" "$home/cfg-numbers"
printf '[viewer]\nffmpeg = "%s/no-such-ffmpeg"\n' "$home" > "$home/cfg-noffmpeg/config.toml"
printf '[panels]\nnumber_keys_as_function_keys = true\n' > "$home/cfg-numbers/config.toml"
if command -v python3 >/dev/null 2>&1; then
python3 - "$home/frame.png" <<'PY'
import struct, sys, zlib
w, h = 160, 90
raw = b"".join(b"\0" + bytes(v for x in range(w) for v in (x * 255 // w, y * 255 // h, 160)) for y in range(h))
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) \
      + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
PY
printf '#!/bin/sh\ncat "%s/frame.png"\n' "$home" > "$home/fake-ffmpeg"; chmod +x "$home/fake-ffmpeg"
printf '[viewer]\nffmpeg = "%s/fake-ffmpeg"\n' "$home" > "$home/cfg-ffmpeg/config.toml"
fi

# A plugin that asks every kind of dialog.
mkdir -p "$home/data/plugins/demo-dialogs" "$home/data/scripts"
cp "$root/scripts/demo-plugin-dialogs.json" "$home/data/plugins/demo-dialogs/plugin.json"
cp "$root/scripts/demo-plugin-dialogs.rhai" "$home/data/plugins/demo-dialogs/main.rhai"

failed=0
cfgdir="$home/cfg"   # a shot may use another settings folder (see below)
shot() { # NAME THEME SIZE KEYS
  local env=(HOME="$home" PNXR_CONFIG_DIR="$cfgdir" PNXR_DATA_DIR="$home/data"
             XDG_RUNTIME_DIR="$home" QT_QPA_PLATFORM="${QT_QPA_PLATFORM:-offscreen}" PNXR_TEST_PALETTE="$2")
  [ "$2" = dark ] && env+=(QT_QUICK_CONTROLS_STYLE=Material QT_QUICK_CONTROLS_MATERIAL_THEME=Dark)
  env "${env[@]}" "$gui" --self-test --size="$3" --keys="$4" \
    --screenshot="$out/$1-$2-$3.png" "$home/left" "$home/right" >/dev/null 2>"$out/$1-$2-$3.log" \
    || { echo "FAILED: $1-$2-$3" >&2; failed=1; }
  # "Unsupported image format" is the case the program handles itself: when the
  # Qt picture plugin is missing it decodes the picture (SC-417), so it is no defect.
  if grep 'qrc:/' "$out/$1-$2-$3.log" | grep -qv 'Unsupported image format'; then
    echo "QML warnings in $1-$2-$3" >&2
    grep 'qrc:/' "$out/$1-$2-$3.log" | grep -v 'Unsupported image format' | head -3 | cut -c1-300 >&2
    warned=1
  fi
}
# The question to allow the plugin comes once; the pictures below come after it.
shot plugin-allow dark 1280x800 "Ctrl+Shift+P Enter"
shot plugin-allowed dark 1280x800 "Ctrl+Shift+P Enter Enter"
# A bookmark that is a startup place, for the question when it is removed.
mkdir -p "$home/cfg-startup"
printf '[[bookmarks]]\nname = "work"\npath = "%s"\n\n[startup]\nright = "bookmark:work"\n' "$home/left" > "$home/cfg-startup/config.toml"
# A script of the user: the command list marks it with a glyph of its own (0.9.6).
printf '// title: Date prefix\n// description: Adds the date to the names\n// category: Files\nlog("hi");\n' > "$home/data/scripts/date-prefix.rhai"
echo "// old" > "$home/data/scripts/tidy.ts"   # the note is shown once, at the next start
shot plugin-old-scripts dark 1280x800 "Down"
for theme in dark light; do
  for size in 1280x800 700x440; do
    shot panels $theme $size "Down"
    shot quick-view $theme $size "Down Ctrl+Q"
    # (first, before shots that move the panels or keep settings)
    # 0.9.9: text selected in the viewer (SC-443), the video picture with and without ffmpeg
    # (SC-444), the command that opens with the system application (SC-445), the number keys
    # on the bar and in the settings (SC-406).
    shot viewer-select $theme $size "Down Down Down Down F3 Shift+Down Shift+Down Shift+Right Shift+Right Shift+Right"
    shot commands-open-system $theme $size "F9 o p e n Space w i t h"
    shot settings-number-keys $theme $size "Ctrl+, n u m b e r"
    cfgdir="$home/cfg-noffmpeg"
    shot quick-view-video-no-ffmpeg $theme $size "Down Down Down Down Down Ctrl+Q"
    cfgdir="$home/cfg-ffmpeg"
    case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) ;; *)
      shot quick-view-video $theme $size "Down Down Down Down Down Ctrl+Q" ;; esac
    cfgdir="$home/cfg-numbers"
    shot number-keys-bar $theme $size "Down"
    cfgdir="$home/cfg"
    shot commands $theme $size "F9"
    # 0.9.5: the file clipboard commands, and the status after Ctrl+C (no shot pastes: a
    # copy would change the folders the later shots use and block them).
    shot commands-clipboard $theme $size "F9 c l i p"
    shot clipboard-copied $theme $size "Down Ctrl+C"
    shot help $theme $size "F1"
    shot search $theme $size "Ctrl+F2"
    shot multi-rename $theme $size "Down Insert Down Insert Shift+F2"
    shot pack $theme $size "Down Shift+F5"
    shot connection $theme $size "Shift+F1 End Enter"
    shot plugins $theme $size "Ctrl+Shift+P End Enter"
    # 0.8.11: the plugins window's repositories (F7) and the official address (F4).
    shot plugins-repos $theme $size "Ctrl+Shift+P End Enter F7"
    shot plugins-official-address $theme $size "Ctrl+Shift+P End Enter F7 F4"
    shot scripts-new $theme $size "F9 s c r i p t s Enter Ctrl+N"
    shot select-mask $theme $size "+"
    # 0.9.2: the quick filter is a bar above the list, not a dialog.
    shot filter-bar $theme $size "Ctrl+S n o"
    shot filter-bar-options $theme $size "Ctrl+S . * Ctrl+R Ctrl+T"
    shot filter-bar-kept $theme $size "Ctrl+S n o Enter"
    # 0.9.2: the box to ask the AI, empty and with a long request (wraps, scrolls).
    # A key is saved in its own settings folder so that the box opens at once.
    mkdir -p "$home/cfg-ai"; cp -r "$home/cfg/." "$home/cfg-ai/"; echo "sk-ant-demo" > "$home/cfg-ai/anthropic-api-key"
    cfgdir="$home/cfg-ai"
    shot ai-helper $theme $size "+ Ctrl+A"
    shot ai-helper-long $theme $size "+ Ctrl+A a l l Space t h e Space j p e g Space p h o t o s Space t a k e n Space l a s t Space s u m m e r Space a n d Space k e e p Space t h e Space o l d e s t Space c o p y Space a l l Space t h e Space j p e g Space p h o t o s Space t a k e n Space l a s t Space s u m m e r Space a n d Space k e e p Space t h e Space o l d e s t Space c o p y Space a l l Space t h e Space j p e g Space p h o t o s Space t a k e n Space l a s t Space s u m m e r Space a n d Space k e e p Space t h e Space o l d e s t Space c o p y"
    cfgdir="$home/cfg"
    # 0.9.3: the AI prompt for a script (hint, example, provider line), and Home.
    cfgdir="$home/cfg-ai"
    shot script-ai-prompt $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+A"
    shot script-ai-prompt-text $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+A d o Space s o m e t h i n g"
    cfgdir="$home/cfg"
    shot home-key $theme $size "Down Home"
    # 0.9.2: the zoom of small pictures is a setting only.
    shot settings-zoom $theme $size "Ctrl+, z o o m"
    # 0.9.2: New text file (name and content).
    shot new-text-file $theme $size "Ctrl+Shift+N n o t e . t x t Tab h e l l o"
    shot stacked $theme $size "F9 s t a c k e d Enter Ctrl+T Ctrl+T Ctrl+T"
    shot settings-find $theme $size "Ctrl+, f o n t"
    shot viewer $theme $size "Down Down F3"
    # 0.9.8: a picture only a Qt plugin reads, and the log of a failed connection test.
    shot viewer-tiff $theme $size "Down Down Down F3"
    shot connection-test-log $theme $size "Shift+F1 End Enter s f t p : / / m e @ n a s . i n v a l i d / x Ctrl+T"
    # 0.9.4: the common help format (key caps, readable width), the fonts settings.
    shot help-script $theme $size "F9 s c r i p t s Enter Ctrl+N F1"
    shot help-viewer $theme $size "Down Down F3 F1"
    shot help-search $theme $size "Ctrl+F2 F1"
    shot settings-fonts $theme $size "Ctrl+, d i a l o g"
    # 0.9.4: the text window (edit, new text file, help).
    shot text-edit $theme $size "Ctrl+Shift+N n o t e s . t x t Tab # Space t o d o Enter Esc"
    shot text-new $theme $size "Ctrl+Shift+N t o d o . t x t Tab o n e"
    shot script-edit $theme $size "F9 s c r i p t s Enter Ctrl+N l e t Space x Space = Space 1 ; Enter Tab / / Space c o u n t"
    shot text-help $theme $size "Ctrl+Shift+N F1"
    shot properties $theme $size "Down Down Ctrl+E"
    shot copy $theme $size "Down Down F5"
    # 0.8.10: the startup settings and the bookmark that cannot be removed.
    shot settings-startup $theme $size "Ctrl+, s t a r t u p"
    cfgdir="$home/cfg-startup"
    shot bookmark-in-use $theme $size "Ctrl+D Delete"
    cfgdir="$home/cfg"
    # Dialogs a plugin asks for (the first Ctrl+Shift+P Enter allows the plugin).
    # 0.9.6: script editor tabs (same size on each), the functions catalogue,
    # the glyph of scripts in the command list, the connection address patterns,
    # the export and import of the settings.
    shot script-tab-code $theme $size "F9 s c r i p t s Enter Ctrl+N Down"
    shot script-tab-metadata $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+PageDown"
    shot script-tab-privileges $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+PageDown Ctrl+PageDown"
    shot script-tab-sandbox $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+PageDown Ctrl+PageDown Ctrl+PageDown"
    shot script-catalogue $theme $size "F9 s c r i p t s Enter Ctrl+N Down Ctrl+L"
    shot script-catalogue-details $theme $size "F9 s c r i p t s Enter Ctrl+N Down Ctrl+L Right"
    shot commands-script-glyph $theme $size "F9 d a t e"
    shot connection-patterns $theme $size "Shift+F1 End Enter"
    shot export-settings $theme $size "F9 e x p o r t Space s e t t i n g s Enter"
    shot import-settings $theme $size "F9 i m p o r t Space s e t t i n g s Enter"
    # 0.9.6: the real mouse (Click, Drag: points of a named field).
    if [ "$size" = 1280x800 ]; then
      cfgdir="$home/cfg-ai"
      shot script-ai-mouse-click $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+A h e l l o w o r l d Click:field-request@40,12 X"
      shot script-ai-mouse-drag $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+A h e l l o w o r l d Drag:field-request@8,12,70,12"
      cfgdir="$home/cfg"
      shot export-settings-mouse $theme $size "F9 e x p o r t Space s e t t i n g s Enter Click:field-passphrase@8,12 a b"
    fi
    # 0.9.7: the tabs keep their layout (the same shots as above must not move rows or the
    # tab bar), Up goes back to the tab bar; the connection form keeps its size and colours.
    shot script-up-to-tabs $theme $size "F9 s c r i p t s Enter Ctrl+N Down Up Right"
    shot script-metadata-up $theme $size "F9 s c r i p t s Enter Ctrl+N Ctrl+PageDown Up"
    shot connection-empty $theme $size "Shift+F1 End Enter"
    shot connection-typing $theme $size "Shift+F1 End Enter s m"
    shot connection-red $theme $size "Shift+F1 End Enter s f t p : / / m e @"
    shot connection-blue $theme $size "Shift+F1 End Enter s f t p : / / n a s / s r v"
    shot connection-blue-login $theme $size "Shift+F1 End Enter d a v s : / / h o s t / d a v"
    shot connection-rclone $theme $size "Shift+F1 End Enter r c l o n e : g d r i v e : P h o t o s"
    shot plugin-confirm $theme $size "Ctrl+Shift+P Enter"
    shot plugin-prompt $theme $size "Ctrl+Shift+P Enter Enter"
    shot plugin-pick $theme $size "Ctrl+Shift+P Enter Enter Enter"
    shot plugin-form $theme $size "Ctrl+Shift+P Enter Enter Enter Enter"
    shot plugin-alert $theme $size "Ctrl+Shift+P Enter Enter Enter Enter Enter"
  done
done
echo "pictures in $out"
# PNXR_STRICT=1 (CI): QML warnings fail the run.
[ "$failed" = 0 ] || exit 1
[ "$warned" = 0 ] || [ -z "${PNXR_STRICT:-}" ] || exit 1
