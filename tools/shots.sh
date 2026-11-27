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
shot 01-bar-dark --dark
shot 02-bar-light --light
shot 03-start-page-dark --dark --panel launcher
shot 04-start-page-light --light --panel launcher
shot 05-search-chrome-dark --dark --panel launcher --query chrome
shot 06-search-wrong-layout-light --light --panel launcher --query "قعسف"
shot 07-search-calculator-dark --dark --panel launcher --query "۱۲×۷+۳"
shot 08-search-setting-light --light --panel launcher --query "dark"
shot 09-quick-panel-dark --dark --panel quick
shot 10-quick-panel-light --light --panel quick
shot 11-bar-activity-sample-dark --dark --activity "AIVA=0.3"
shot 12-bar-dark-150pct --dark --scale 1.5
shot 13-start-page-light-150pct --light --scale 1.5 --panel launcher
shot 14-quick-panel-dark-150pct --dark --scale 1.5 --panel quick
