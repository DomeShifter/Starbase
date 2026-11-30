#!/usr/bin/env python3
# Last updated: 2026-11-30T18:56:56Z
"""Real-input check for card 139 (two-line list rows centred, list card edge not cut off).
Run:  two-line-rows-input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Needs at least one Photos folder listed (Settings > Photos). For each row target `...list_row...` the
`<row>:words` target (centre of the name + path block) must sit within 1 px of the row centre.
Screenshot shots/<browser>-rows-photos: LOOK: name and path centred level with the folder icon,
pencil and X; the card's bottom edge and rounded corners drawn in full under the last row."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def main():
    a = sys.argv[1:]; base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    S.open("drive"); S.click_text("Settings"); S.click_text("Photos"); S.wait_text("Photos folders"); time.sleep(1)
    snap = S.snapshot() or {}
    targets = snap.get("targets", snap)
    rows = [k for k in targets if "list_row" in k and k.count(":") == k.split("list_row")[0].count(":") + 1]
    rec("photos rows found", bool(rows), str(rows[:3]))
    for k in rows:
        w = targets.get(k + ":words")
        if w:
            off = w[1] - targets[k][1]
            rec("centred " + k, abs(off) <= 1.0, f"{off:+.1f} px")
    os.makedirs("shots", exist_ok=True); S.pg.screenshot(path=f"shots/{br}-rows-photos.png")
    S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
