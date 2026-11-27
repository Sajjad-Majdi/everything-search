#!/usr/bin/env bash
# Screenshots of the bar, launcher and quick panel, drawn offscreen by RustTaskbar.exe --shot, each run on a new
# hidden desktop through `rtb run-hidden` (no window is made; nothing shows on the screen). Real data, read-only.
# Usage: tools/shots.sh OUT_DIR [debug|release]
# Side files (result text, step log) and the shot data folder go to %TEMP%\rtb-shot-data; nothing is deleted.
set -u
OUT="$1"
PROFILE="${2:-debug}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/$PROFILE"
SIDE="${TEMP:-/tmp}/rtb-shot-data"
mkdir -p "$OUT" "$SIDE"
OUTW="$(cygpath -w "$OUT")"
EXE="$(cygpath -w "$BIN/RustTaskbar.exe")"
DATA="$(cygpath -w "$SIDE")"
shot() {
  local name="$1"; shift
  "$BIN/rtb.exe" run-hidden 90 "$EXE" --shot "$OUTW\\$name.png" --data "$DATA" "$@" > /dev/null
  echo "$name: $(cat "$OUT/$name.png.txt" 2>/dev/null)"
  mv -f "$OUT/$name.png.txt" "$OUT/$name.png.log" "$SIDE/" 2>/dev/null
}
shot v2-01-bar-dark --dark
shot v2-02-bar-light --light
shot v2-03-start-page-dark --dark --panel start
shot v2-04-start-page-light --light --panel start
shot v2-05-search-page-dark --dark --panel search
shot v2-06-search-chrome-light --light --panel search --query chrome
shot v2-07-search-wrong-layout-dark --dark --panel search --query "قعسف"
shot v2-08-quick-panel-light --light --panel quick
shot v2-09-bar-dark-150pct --dark --scale 1.5
shot v2-10-start-page-light-150pct --light --scale 1.5 --panel start
