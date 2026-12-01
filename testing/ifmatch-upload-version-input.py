#!/usr/bin/env python3
"""Sheets history "Upload new version…" still works with If-Match (PR #214), Chromium + Firefox.
    ifmatch-upload-version-input.py --testn 51"""
import io, json, os, subprocess, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
ROW = (388, 340)


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                s.sign_in("ada")
                api = f"{s.base}/api/files"
                name = f"Versioned {br} {int(time.time()) % 100000}.xlsx"
                made = s.pg.request.post(f"{api}?name={name}&as_is=1", data=b"v1-bytes", headers={"Content-Type": "application/octet-stream"})
                assert made.status == 201, made.status
                fid = made.json()["id"]
                s.open("drive"); time.sleep(3)
                s.click_xy(500, 32); subprocess.run(["xdotool", "type", "--delay", "40", name[:-5]]); s.key("Return"); time.sleep(3); s.shot(f"{br}-drive-list"); s.right_click_xy(*ROW); time.sleep(1); s.shot(f"{br}-drive-menu")
                s.click_text("Version history"); time.sleep(2)
                s.shot(f"{br}-drive-history")
                newfile = f"/tmp/ifm_new_{br}.xlsx"
                open(newfile, "wb").write(b"v2-bytes-longer")
                with s.pg.expect_file_chooser(timeout=15000) as fc:
                    s.click_text("versions upload")
                fc.value.set_files(newfile)
                time.sleep(6)
                s.shot(f"{br}-drive-uploaded")
                body = s.pg.request.get(f"{api}/{fid}").body()
                ok = body == b"v2-bytes-longer"
                print(f"{'PASS' if ok else 'FAIL'} [{br}] Upload new version replaced the file body: {body!r}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/ifm"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/ifmup", pyname="ifm_up_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn) else 0)
