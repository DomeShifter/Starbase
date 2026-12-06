#!/usr/bin/env python3
"""Card 163 slice 5: one run of Version history in Sheets, Docs, Slides and Drive, real input,
Chromium + Firefox at 1280 (and 640). It runs each app's own script (they seed their own data and
pass on main): list shows, a named version, Restore, Undo (Sheets, Docs, Slides; Drive has no Undo
toast), viewer sees the list but cannot restore. Also runs the guard against hand-built version URLs.
    history-all-apps-input.py --testn 26 [--widths 1280,640]
Exit 0 only if every app passes."""
import os, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
a = sys.argv[1:]
testn = a[a.index("--testn") + 1]
widths = (a[a.index("--widths") + 1] if "--widths" in a else "1280,640").split(",")

JOBS = []
JOBS.append(("guard", ["bash", os.path.join(ROOT, "scripts/check-version-urls.sh")], {}))
JOBS.append(("sheets", [sys.executable, f"{HERE}/sheets-history-input.py", "--testn", testn, "--widths", ",".join(widths)], {}))
JOBS.append(("docs", [sys.executable, f"{HERE}/docs-history-client-input.py", "--testn", testn, "--widths", ",".join(widths)], {}))
JOBS.append(("slides", [sys.executable, f"{HERE}/history-panel-input.py", "--testn", testn], {}))
for w in widths:
    JOBS.append((f"drive-{w}", [sys.executable, f"{HERE}/drive-history-panel-input.py", "--testn", testn], {"WIDTH": w}))

bad = []
for name, cmd, env in JOBS:
    print(f"=== {name}", flush=True)
    rc = subprocess.run(cmd, env={**os.environ, **env}).returncode
    print(f"{'PASS' if rc == 0 else 'FAIL'} {name} (rc {rc})", flush=True)
    if rc:
        bad.append(name)
print("ALL PASS" if not bad else f"FAILED: {bad}")
sys.exit(1 if bad else 0)
