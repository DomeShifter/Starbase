#!/usr/bin/env python3
"""Card 340: one list of file kinds and one "today" in Drive, in a real browser. A picture of the Type column;
search finds a word inside a template and a file with macros; in a time zone far ahead of UTC and in one far behind it,
the chip Modified > Today finds the files under the heading Today, which are those of the browser's own calendar day.
Real clicks and keys, an own account with made-up files. Only the dates are made up on the way to the page: every file
is one hour older than the one before. SBK_BROWSER=chromium|firefox. Exit 1 on any FAIL."""
import datetime as dt, io, json, os, re, subprocess, sys, time, zipfile
from zoneinfo import ZoneInfo
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
ZONES = ["Pacific/Kiritimati", "Pacific/Pago_Pago"]  # 25 hours apart: never the same day
HOURS = 48
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{B}] {what}", str(d)[:600], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def office(part, xml):
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        z.writestr("[Content_Types].xml", "<Types/>")
        z.writestr(part, xml)
    return b.getvalue()


def key(*keys, pause=0.7):
    for k in keys:
        subprocess.run(["xdotool", "key", k], check=True)
        time.sleep(pause)


def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.4)
    return None


WORD = office("word/document.xml", '<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>kangaroo</w:t></w:r></w:p></w:body></w:document>')
KINDS = {"a letter.dotx": "Document", "b letter.docm": "Document", "c talk.potx": "Presentation", "d talk.ppsx": "Presentation",
         "e table.xlsx": "Spreadsheet", "f notes.txt": "Text"}
START = int(time.time())

with session(browser=B, verify_theme=False, fresh_user=True) as s:
    base, me = s.base, s.user
    api = s.ctx.request

    def put(folder, name, data):
        r = api.post(f"{base}/api/files?folder={folder}&name={name}&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
        assert r.status in (200, 201), (r.status, r.text()[:200])

    with U.setup_phase("made-up files"):
        for n in KINDS:
            put(me, n.replace(" ", "%20"), WORD if n[-4:] in ("dotx", "docm") else b"some words")
        for f in ["Hours"]:
            r = api.post(f"{base}/api/folders?name={f}&parent={me}")
            assert r.status in (200, 201), r.status
        for h in range(HOURS):
            put(f"{me}/Hours", f"hour{h:02}.txt", b"x")

    def older(v):
        """The dates made up: hourNN was changed NN hours before this run."""
        if isinstance(v, dict):
            m = re.fullmatch(r"hour(\d\d)\.txt", str(v.get("name")))
            if m and "modified" in v:
                v["modified"] = START - int(m[1]) * 3600
            for x in v.values():
                older(x)
        elif isinstance(v, list):
            for x in v:
                older(x)

    def answer(route):
        if route.request.method != "GET":
            return route.continue_()
        r = route.fetch()
        if b"hour00.txt" not in r.body():
            return route.fulfill(response=r)
        try:
            v = r.json()
        except ValueError:
            return route.fulfill(response=r)
        older(v)
        route.fulfill(status=r.status, content_type="application/json", body=json.dumps(v))

    for zone in ZONES:
        z = zone.split("/")[1]
        ctx = s.browser.new_context(color_scheme=s.scheme, viewport={"width": 1300, "height": 900}, timezone_id=zone,
                                    storage_state=s.ctx.storage_state(), service_workers="block")
        ctx.route("**/api/**", answer)
        p = ctx.new_page()
        s.goto("/?app=drive&test", p)
        p.bring_to_front()
        files = lambda: {f["name"] for f in U.home(p).get("files") or []}
        assert wait(lambda: "e table.xlsx" in files(), 30), sorted(files())
        assert p.evaluate("Intl.DateTimeFormat().resolvedOptions().timeZone") == zone

        if zone == ZONES[0]:
            if not U.home(p).get("list"):
                U.click_target(p, "List", settle=1.2)
            s.shot(f"c340-{B}-type-column", p)

        def search(words):
            U.click_target(p, "workspace:search" if "workspace:search" in U.targets(p) else "drive:search", settle=0.6)
            key("ctrl+a", pause=0.2)
            subprocess.run(["xdotool", "type", "--delay", "60", words], check=True)
            time.sleep(1.5)

        if zone == ZONES[0]:
            search("kangaroo")
            found = lambda: {f["name"] for f in U.home(p)["files"]}
            check(wait(lambda: found() == {"a letter.dotx", "b letter.docm"}, 15), "a word inside a template and a file with macros is found", found())
            s.shot(f"c340-{B}-search", p)

        now = dt.datetime.now(ZoneInfo(zone)).date()
        day = {f"hour{h:02}.txt" for h in range(HOURS) if dt.datetime.fromtimestamp(START - h * 3600, ZoneInfo(zone)).date() == now}
        utc = {f"hour{h:02}.txt" for h in range(HOURS) if dt.datetime.fromtimestamp(START - h * 3600, dt.timezone.utc).date() == dt.datetime.now(dt.timezone.utc).date()}
        print(z, "today here", len(day), "files; today in UTC", len(utc), flush=True)
        search("hour")
        assert wait(lambda: len(files()) == HOURS), len(files())
        U.click_target(p, "Modified", settle=1.0)
        U.click_target(p, "Today", settle=1.2)
        check(files() == day, f"{z}: Modified, Today finds the files of today there", (len(files()), len(day)))
        s.shot(f"c340-{B}-today-{z}", p)

        s.goto("/?app=drive&test", p)
        U.wait_target(p, "item:Hours")
        p.mouse.dblclick(*U.targets(p)["item:Hours"][:2])
        assert wait(lambda: len(files()) == HOURS), len(files())
        U.click_target(p, "Sort", settle=1.0)
        U.click_target(p, "Group by date", settle=1.2)
        key("Escape")
        sort = U.home(p).get("sort") or {}
        heads = [(g.get("words"), g.get("n")) for g in sort.get("groups") or []]
        check(heads and heads[0] == ("Today", len(day)), f"{z}: the heading Today holds the same files", (heads, sort.get("groups")))
        s.shot(f"c340-{B}-group-{z}", p)
        ctx.close()

print(f"{len(FAILS)} FAIL", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
