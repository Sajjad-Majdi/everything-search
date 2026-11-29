"""Rust Seek & Date screenshots: the clock face (both themes, 100 % and 150 %), the calendar flyout and the Win+F
search page, drawn offscreen by RustSeekDate.exe --shot, each run on a new hidden desktop through `rtb run-hidden`
(no window is made; nothing shows on the screen). Real data, read-only.
Usage: python tools/shots-clock.py OUT_DIR [debug|release] [name-filter]
The exes come from CARGO_TARGET_DIR when it is set. Side files (result text) stay next to the pictures."""
import os, subprocess, sys

out = os.path.abspath(sys.argv[1])
profile = sys.argv[2] if len(sys.argv) > 2 else "debug"
only = sys.argv[3] if len(sys.argv) > 3 else ""
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
target = os.environ.get("CARGO_TARGET_DIR") or os.path.join(root, "target")
bin_dir = os.path.join(target, profile)
data = os.path.join(os.environ.get("TEMP", out), "rsd-shot-data")
os.makedirs(out, exist_ok=True)
os.makedirs(data, exist_ok=True)

SHOTS = [
    ("c01-face-dark", "--kind face --dark"),
    ("c02-face-light", "--kind face --light"),
    ("c03-face-dark-150", "--kind face --dark --scale 1.5"),
    ("c04-face-light-150", "--kind face --light --scale 1.5"),
    ("c05-calendar-dark", "--kind calendar --dark"),
    ("c06-calendar-light", "--kind calendar --light"),
    ("c07-calendar-light-150", "--kind calendar --light --scale 1.5"),
    ("c08-search-empty-dark", "--kind search --dark"),
    ("c09-search-chrome-light", "--kind search --light --query chrome"),
    ("c10-search-files-dark", "--kind search --dark --query rust"),
    ("c11-search-calendar-light", "--kind search --light --query calendar"),
]
for name, args in SHOTS:
    if only and only not in name:
        continue
    png = os.path.join(out, name + ".png")
    cmd = [os.path.join(bin_dir, "rtb.exe"), "run-hidden", "60", os.path.join(bin_dir, "RustSeekDate.exe"), "--shot", png, "--data", data] + args.split()
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
    res = open(png + ".txt", encoding="utf-8").read().strip() if os.path.exists(png + ".txt") else "no result: " + r.stdout.strip()[:200]
    print(name, res[:160])
