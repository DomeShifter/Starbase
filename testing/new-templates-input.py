#!/usr/bin/env python3
"""Real-input check for card 293 step 7: templates inside the New popup.

    starbase-browser-kit run JOB testing/new-templates-input.py        (SBK_BROWSER=firefox, or the argument `firefox`)

Drive > New > New document opens the popup (targets new:*): (1) template cards CV / Letter / Meeting notes / Report are
there (and their pictures are drawn: screenshot); (2) picking CV and Create makes a .docx from that template (bigger
than a blank one); (3) a name of "." makes "Untitled document*.docx"; (4) Cancel makes no file.
"""
import os, sys, time


def remote(br, base):
    sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
    sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
    from starbase_ui import Session
    fails = []

    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)

    with Session(br, base=base, outdir=os.environ.get("SBK_SHOTS", "shots")) as s:
        s.sign_in("ada")
        s.open("drive")
        time.sleep(3)
        tg = lambda: s.snapshot().get("targets") or {}
        files = lambda: {f["name"]: f for f in (s.snapshot("home.files") or [])}

        def open_popup():
            for _ in range(3):
                s.click_text("New")
                if s.wait_for(lambda: "New document" in tg(), secs=5):
                    break
            s.click_text("New document")
            return s.wait_for(lambda: "new:create" in tg(), secs=15)

        def back_to_drive():
            # Create opens the new file in its editor: wait for that, then return to Drive.
            time.sleep(6)
            for pg in list(s.ctx.pages):
                if pg is not s.pg:
                    pg.close()
            s.open("drive"); time.sleep(3)

        def set_name(txt):
            s.click_text("new:name"); s.key("Control+a"); s.pg.keyboard.type(txt); time.sleep(0.8)

        before = set(files())
        check("1 popup opens", bool(open_popup()))
        cards = [k for k in tg() if k.startswith("new:card:")]
        check("1 template cards", all(f"new:card:{n}" in cards for n in ("CV", "Letter", "Meeting notes", "Report")), cards)
        s.shot(f"{br}-1-popup-cards")
        # 2. CV
        name = s.unique("cvtest")
        s.click_text("new:card:CV"); time.sleep(0.8)
        set_name(name)
        s.click_text("new:create")
        back_to_drive()
        got = s.wait_for(lambda: f"{name}.docx" in files(), secs=20)
        check("2 CV file created", bool(got), sorted(set(files()) - before))
        def size_of(fn):
            f = files().get(fn) or {}
            fid = f.get("id")
            r = s.ctx.request.get(s.base + f"/api/files/{fid}") if fid else None
            return len(r.body()) if r is not None and r.status == 200 else None
        cv_size = size_of(f"{name}.docx")
        # blank for comparison
        time.sleep(1)
        check("2 popup closed", "new:create" not in tg())
        blank = s.unique("blank")
        open_popup(); set_name(blank); s.click_text("new:create"); back_to_drive()
        s.wait_for(lambda: f"{blank}.docx" in files(), secs=20)
        bl_size = size_of(f"{blank}.docx")
        check("2 CV bigger than blank", bool(cv_size and bl_size and cv_size > bl_size), f"cv={cv_size} blank={bl_size}")
        # 3. dots
        time.sleep(1)
        b3 = set(files())
        open_popup(); set_name("."); s.shot(f"{br}-3-dots"); s.click_text("new:create"); back_to_drive()
        got = s.wait_for(lambda: any(n.startswith("Untitled document") for n in set(files()) - b3), secs=20)
        check("3 '.' gets the default name", bool(got), sorted(set(files()) - b3))
        # 4. cancel
        time.sleep(1)
        b4 = set(files())
        open_popup(); set_name(s.unique("nope")); s.click_text("new:cancel")
        s.wait_for(lambda: "new:create" not in tg(), secs=10)
        time.sleep(2)
        check("4 Cancel makes nothing", set(files()) == b4 and "new:create" not in tg(), sorted(set(files()) ^ b4))
        s.shot(f"{br}-4-cancelled")
    print(br, "PASS" if not fails else f"FAIL: {fails}")
    sys.exit(0 if not fails else 1)


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    remote(pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium"), os.environ.get("SBK_BASE"))
