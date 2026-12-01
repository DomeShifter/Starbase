#!/usr/bin/env python3
"""Real input for card #71 PR 1: the shared folder picker, as Settings > Folders "Change folder" uses it.

Chromium + Firefox. Light by default; dark with STARBASE_THEME=dark.
Run:  python3 testing/folder-picker-input.py --testn N

Real clicks/keys: right-click the avatar > Settings > Folders > Drive folders > Edit (the "Change folder" pop-up);
it opens inside the current folder; the breadcrumb's "Starbase Drive" goes back up; a double-click on PickA goes inside
(breadcrumb Starbase Drive › PickA); the ▸ arrow on Inner goes inside it; Backspace goes back up; a click on Inner
selects it and the main button reads "Use Inner"; Esc closes without changing the list; reopen, select Inner,
press "Use Inner": the Drive list now shows ada/PickA/Inner. Restores the Drive list at the end.
Counts changes against what it read first (the test library is not empty)."""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""
P = "settings:folders:drive"


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        ed = lambda: state().get("editor") or {}  # noqa: E731
        for name in ("PickA", "PickA/Inner"):
            parent, _, leaf = f"ada/{name}".rpartition("/")
            if f"ada/{name}" not in call("GET", f"api/files?folder={parent}", None)[1]["folders"]:
                call("POST", f"api/folders?path={parent.replace('/', '%2F')}&name={leaf}", None)
        before = call("GET", "api/library-paths", None)[1]["drive"]
        start = before[0]["path"]
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg(f"{P}:edit:{start}"), secs=8), "no Edit on the Drive list"
        s.click_text(f"{P}:edit:{start}")
        assert s.wait_for(lambda: ed().get("editing") and not ed().get("loading"), secs=8), ed()
        s.shot(f"{browser}-picker-open")
        s.click_text(f"{P}:crumb:0")
        assert s.wait_for(lambda: ed().get("at") == "" and "PickA" in ed().get("folders", []), secs=8), ("crumb", ed())
        s.double_click_text(f"{P}:browse:PickA")
        assert s.wait_for(lambda: ed().get("crumbs") == ["Starbase Drive", "PickA"], secs=8), ("double-click", ed())
        assert s.wait_for(lambda: "Inner" in ed().get("folders", []), secs=8), ed()
        s.click_text(f"{P}:open:Inner")
        assert s.wait_for(lambda: ed().get("at") == "PickA/Inner" and not ed().get("loading"), secs=8), ("arrow", ed())
        s.shot(f"{browser}-picker-empty")
        s.key("BackSpace")
        assert s.wait_for(lambda: ed().get("at") == "PickA" and not ed().get("loading"), secs=8), ("backspace", ed())
        s.click_text(f"{P}:browse:Inner")
        assert s.wait_for(lambda: ed().get("selected") == "Inner", secs=6), ("select", ed())
        assert ed().get("main") == "Use Inner" and ed().get("will_use") == "Will use: Starbase Drive › PickA › Inner", ed()
        s.shot(f"{browser}-picker-selected")
        s.key("Escape")
        assert s.wait_for(lambda: not state().get("editor"), secs=6), "Esc did not close"
        assert [e["path"] for e in call("GET", "api/library-paths", None)[1]["drive"]] == [e["path"] for e in before], "Esc changed the list"
        s.click_text(f"{P}:edit:{start}")
        assert s.wait_for(lambda: ed().get("editing") and not ed().get("loading"), secs=8)
        s.click_text(f"{P}:crumb:0")
        assert s.wait_for(lambda: "PickA" in ed().get("folders", []), secs=8)
        s.double_click_text(f"{P}:browse:PickA")
        assert s.wait_for(lambda: "Inner" in ed().get("folders", []), secs=8)
        s.click_text(f"{P}:browse:Inner")
        assert s.wait_for(lambda: ed().get("main") == "Use Inner", secs=6), ed()
        s.click_text(f"{P}:use")
        ok = s.wait_for(lambda: "ada/PickA/Inner" in [r["path"] for r in state().get("drive", [])], secs=8)
        s.shot(f"{browser}-picker-used")
        print(browser, "drive list after Use:", [r["path"] for r in state().get("drive", [])])
        for e in call("GET", "api/library-paths", None)[1]["drive"]:
            call("DELETE", f"api/library-paths/drive/{e['id']}", None)
        for e in before:
            call("POST", "api/library-paths/drive", {"path": e["path"]})
        return ok


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "folder-picker"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-folder-picker", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
