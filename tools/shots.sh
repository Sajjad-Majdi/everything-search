#!/usr/bin/env bash
# Screenshots of the bar, launcher and quick panel, drawn offscreen by RustTaskbar.exe --shot, each run on a new
# hidden desktop through `rtb run-hidden` (no window is made; nothing shows on the screen). Real data, read-only.
# Usage: tools/shots.sh OUT_DIR [debug|release] [r13]   (r13: the round-13 Settings, Quick Settings and search shots)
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
if [ "${3:-}" = "r13" ]; then
  for i in 0 1 2 3 4; do shot "r13-settings-sec$i-dark" --dark --panel settings --set "sec=$i"; done
  shot r13-settings-sec2-moved-light --light --panel settings --set "sec=2,moved=1"
  shot r13-settings-ai-signed-in-light --light --panel settings-ai --set "sec=4,account=2"
  shot r13-settings-ai-one-signed-in-dark --dark --panel settings-gemini --set "sec=4,account=1"
  shot r13-quick-vpn-dark --dark --panel quick --set "vpn=1"
  shot r13-quick-vpn-page1-light --light --panel quick --set "vpn=2"
  shot r13-search-set-dark --dark --panel search --query ":set display"
  shot r13-search-ghost-light --light --panel search --query ":se"
  exit 0
fi
shot v3-01-bar-workspaces-dark --dark --workspaces "Main,AIVA,Thesis"
shot v3-02-bar-workspaces-light --light --workspaces "Main,AIVA,Thesis" --ws-cur 1
shot v3-03-right-click-menu-dark --dark --panel menu
shot v3-04-right-click-menu-light --light --panel menu
shot v3-05-window-preview-dark --dark --panel preview
shot v3-06-settings-dark --dark --panel settings
shot v3-07-settings-light --light --panel settings
shot v3-08-workspace-menu-dark --dark --panel wsmenu --workspaces "Main,AIVA,Thesis"
shot v3-09-start-page-dark --dark --panel start --workspaces "Main,AIVA"
shot v3-10-quick-panel-light-150pct --light --scale 1.5 --panel quick
