"""v4 screenshots: the new Start page and search page, drawn offscreen by RustTaskbar.exe --shot, each run on a
new hidden desktop through `rtb run-hidden` (no window is made; nothing shows on the screen). Real data, read-only.
Usage: python tools/shots-v4.py OUT_DIR [debug|release] [name-filter]
Side files (result text, step log) stay next to the pictures; nothing is deleted."""
import os, subprocess, sys

out = os.path.abspath(sys.argv[1])
profile = sys.argv[2] if len(sys.argv) > 2 else "debug"
only = sys.argv[3] if len(sys.argv) > 3 else ""
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
bin_dir = os.path.join(root, "target", profile)
data = os.path.join(os.environ.get("TEMP", out), "rtb-shot-data")
os.makedirs(out, exist_ok=True)
os.makedirs(data, exist_ok=True)

SHOTS = [
    ("v8-01-quick-dark", "--dark --panel quick"),
    ("v8-02-quick-light", "--light --panel quick"),
    ("v8-03-bg-dark", "--dark --panel q-bg"),
    ("v8-04-bg-light", "--light --panel q-bg"),
    ("v8-05-meter-all", "--dark --set net=1,cpu=1,ram=1,gpu=1"),
    ("v8-06-meter-net", "--light --set net=1,cpu=0,ram=0,gpu=0"),
    ("v8-07-langpop-dark", "--dark --set fold=1,langpop=1"),
    ("v8-08-power-dark", "--dark --panel start-power"),
    ("v7-04-settings-light", "--light --panel settings"),
    ("v7-05-settings-dark", "--dark --panel settings-gemini"),
    ("v7-06-settings-small-light", "--light --panel settings --size 1366x768 --scale 1.25"),
    ("v7-01-calendar-light", "--light --panel calendar"),
    ("v7-02-calendar-dark", "--dark --panel calendar"),
    ("v7-03-calendar-top-dark", "--dark --panel calendar --set fold=0"),
    ("v6-01-high-glass-dark", "--dark --panel none --set transp=100,strength=50"),
    ("v6-02-high-glass-light", "--light --panel none --set transp=100,strength=50"),
    ("v6-03-transp-off-strong-dark", "--dark --panel none --set transp=0,strength=100"),
    ("v6-04-medium-subtle-light", "--light --panel none --set transp=66,strength=0"),
    ("v6-05-desktops-dark", "--dark --panel none --set left=1,desks=3"),
    ("v6-06-left-nothing-light", "--light --panel none --set left=2"),
    ("v6-07-status-folded-dark", "--dark --panel none --set fold=1"),
    ("v6-08-status-half-open-dark", "--dark --panel none --set fold=1,foldk=0.5"),
    ("v6-09-magnify-dark", "--dark --panel none --set magx=1010"),
    ("v6-10-magnify-light", "--light --panel none --set magx=900"),
    ("v6-11-settings-dark", "--dark --panel settings"),
    ("v6-12-settings-small-screen-light", "--light --panel settings-gemini --size 1366x768"),
    ("v4-01-start-dark", "--dark --panel start --sel 0"),
    ("v4-02-start-light", "--light --panel start --sel 7"),
    ("v4-03-start-power-dark", "--dark --panel start-power"),
    ("v4-04-start-menu-light", "--light --panel start-menu --sel 1"),
    ("v4-05-all-apps-dark", "--dark --panel start-all --sel 3"),
    ("v4-06-letters-light", "--light --panel start-letters"),
    ("v4-07-search-empty-dark", "--dark --panel search"),
    ("v4-08-search-chrome-light", "--light --panel search --query chrome --sel 1"),
    ("v4-09-search-files-dark", "--dark --panel search --query rust --scope 2 --sel 2"),
    ("v4-10-search-none-light", "--light --panel search --query qqzzxxq"),
    ("v4-11-search-calc-dark", "--dark --panel search --query 12*7+3"),
    ("v4-12-start-dark-150", "--dark --scale 1.5 --panel start"),
    ("v4-13-search-settings-light", "--light --panel search --query dark"),
    ("v4-14-search-power-dark", "--dark --panel search --query shut"),
    ("v4-15-search-persian-light", "--light --panel search --query تلگرام"),
    ("v4-16-quick-dark", "--dark --panel quick"),
    ("v4-21-quick-light", "--light --panel quick"),
    ("v4-22-quick-ai-done-dark", "--dark --panel quick-ai-done"),
    ("v4-23-quick-ai-working-light", "--light --panel quick-ai-working"),
    ("v4-24-quick-ai-error-dark", "--dark --panel quick-ai-error"),
    ("v4-25-settings-dark", "--dark --panel settings"),
    ("v4-26-settings-off-light", "--light --panel settings-off"),
    ("v4-27-settings-ai-dark", "--dark --panel settings-ai"),
    ("v4-28-settings-gemini-light", "--light --panel settings-gemini"),
    ("v5-01-q-tiles-dark", "--dark --panel quick"),
    ("v5-02-q-wifi-dark", "--dark --panel q-wifi"),
    ("v5-03-q-wifi-open-light", "--light --panel q-wifi-open"),
    ("v5-04-q-bt-dark", "--dark --panel q-bt"),
    ("v5-05-q-sound-light", "--light --panel q-sound"),
    ("v5-06-q-project-dark", "--dark --panel q-project"),
    ("v5-07-q-a11y-light", "--light --panel q-a11y"),
    ("v5-08-menu-lang-dark", "--dark --panel menu-lang"),
    ("v5-09-menu-bar-light", "--light --panel menu-bar"),
    ("v5-10-menu-clock-dark", "--dark --panel menu-clock"),
    ("v5-11-search-app-dark", "--dark --panel search --query chrome"),
    ("v5-12-search-app-light-150", "--light --scale 1.5 --panel search --query telegram"),
    ("v5-13-tip-quick-dark", "--dark --panel tip-quick"),
    ("v5-14-tip-clock-light", "--light --panel tip-clock"),
    ("v4-17-start-search-dark", "--dark --panel start-search --query chrome --sel 1"),
    ("v4-18-start-folders-light", "--light --panel start-folders --sel 1"),
    ("v4-19-start-folder-dark", "--dark --panel start-folder --sel 0"),
    ("v4-20-start-search-files-light", "--light --panel start-search --query rust --scope 2"),
]
for name, args in SHOTS:
    if only and only not in name:
        continue
    png = os.path.join(out, name + ".png")
    cmd = [os.path.join(bin_dir, "rtb.exe"), "run-hidden", "60", os.path.join(bin_dir, "RustTaskbar.exe"), "--shot", png, "--data", data] + args.split()
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
    res = open(png + ".txt", encoding="utf-8").read().strip() if os.path.exists(png + ".txt") else "no result: " + r.stdout.strip()[:200]
    print(name, res[:90])
