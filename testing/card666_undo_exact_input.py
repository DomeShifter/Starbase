#!/usr/bin/env python3
"""Real-input check of card 666: Undo on a person's page. Usage:
card666_undo_exact_input.py [URL] [--browser chromium|firefox]   (through starbase-browser-kit / sb-run-script)
The people are made up: the page's People calls are answered here by a small pretend server that keeps who has which face
(drawn faces, "Sam", 24 of them, 24 pictures). The real server's side is people_undo_tests.rs.
With the mouse and the keyboard, dark and light: Hide two faces, Undo, they are back; Undo pressed before Hide was answered; Undo while
one face went to somebody else (it stays there and the bar says so); Undo that is refused, then pressed again; Yes, and Undo, also one that leaves the Yes;
"Sam isn't in these…" on the Photos tab with a name typed, and Undo. Every time the bar and the pretend server
must agree. Exit 0 pass, 1 FAIL, 3 INVALID."""
import json, os, sys, time
from urllib.parse import parse_qs, urlparse

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
NEEDS = {"binds": [], "users": ["ada"]}
N, CHECK = 24, 6


def drawn_face(k):
    """A cartoon face as a PNG (nobody's)."""
    import struct, zlib
    skin = [(241, 205, 170), (198, 142, 102), (120, 80, 56), (226, 178, 140)][k % 4]
    hair = [(60, 40, 30), (190, 140, 60), (30, 30, 34), (150, 70, 40), (170, 170, 175)][k % 5]
    n, rows = 64, []
    for y in range(n):
        row = bytearray(b"\0")
        for x in range(n):
            u, v = (x - 32) / 32, (y - 33) / 32
            c = (120, 160, 190)
            if (u / 0.62) ** 2 + ((v + 0.12) / 0.78) ** 2 < 1: c = hair
            if (u / 0.52) ** 2 + ((v - 0.06) / 0.64) ** 2 < 1 and v > -0.3: c = skin
            if (abs(u) - 0.2) ** 2 + (v + 0.04) ** 2 < 0.005: c = (30, 30, 30)
            row += bytes(c)
        rows.append(bytes(row))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", n, n, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"".join(rows))) + chunk(b"IEND", b"")


class Pretend:
    """Who has which face, and what each press changed."""

    def __init__(self):
        self.at = {1000 + i: ("Sam", i >= CHECK) for i in range(N)}  # face -> (person or what it is, confirmed)
        self.done, self.refuse, self.keep_yes = {}, 0, False

    def sams(self):
        return [f for f, (p, _) in self.at.items() if p == "Sam"]

    def act(self, act, b):
        ids = b.get("faces") or [1000 + int(p[3:]) for p in b["photos"]]
        if b["send"] in self.done and self.done[b["send"]] is None:
            return 409, {"error": "That was undone already."}
        was = {f: self.at[f] for f in ids if self.at[f][0] == "Sam" and not (act == "confirm" and self.at[f][1])}
        for f in was:
            self.at[f] = ("Sam", True) if act == "confirm" else (b.get("move_to_name") or act, False)
        self.done[b["send"]] = {f: (was[f], self.at[f]) for f in was}
        return 200, {"id": "p1", "changed": len(was), "left": len(ids) - len(was), "record": len(self.done)}

    def undo(self, b):
        if self.refuse:
            self.refuse -= 1
            return 500, {"error": "couldn't save"}
        if self.keep_yes:  # the change that had put the face with Sam was undone meanwhile: only the Yes says it is Sam
            self.keep_yes = False
            return 200, {"back": 0, "left": 1, "yes": 1, "early": 0}
        back = left = early = 0
        for s in b["sends"]:
            if s not in self.done:
                early, self.done[s] = early + 1, None
                continue
            for f, (was, now) in (self.done[s] or {}).items():
                if self.at[f] == now: self.at[f], back = was, back + 1
                else: left += 1
            self.done[s] = None
        return 200, {"back": back, "left": left, "yes": 0, "early": early}


def main():
    from starbase_ui import Session, click_target, wait_target

    a = sys.argv[1:]
    base = next((x for x in a if x.startswith("http")), None)
    br = a[a.index("--browser") + 1] if "--browser" in a else (os.environ.get("SBK_BROWSER") or "chromium")
    res, pngs = [], [drawn_face(k) for k in range(20)]

    def rec(name, ok, detail=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + name + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
        return bool(ok)

    def run(theme):
        srv, held = Pretend(), []
        hold = {"on": False}
        face = lambda f: {"face": f, "id": f"pic{f - 1000}", "v": f"v{f - 1000}", "box": [0.1, 0.1, 0.8, 0.8], "suggest": None, "grp": None,
                          "sure": 95 if srv.at[f][1] else 30}

        def answer(route):
            u, req = urlparse(route.request.url), route.request
            q, path = parse_qs(u.query), u.path
            say = lambda v, code=200: route.fulfill(status=code, content_type="application/json", body=json.dumps(v))
            if req.method == "POST":
                b, act = json.loads(req.post_data or "{}"), path.rsplit("/", 1)[1]
                if act == "undo":
                    code, v = srv.undo(b)
                    return say(v, code)
                if hold["on"]:
                    return held.append((route, act, b))  # it arrives later
                code, v = srv.act(act, b)
                return say(v, code)
            mine = srv.sams()
            of = [f for f in mine if not srv.at[f][1]] if q.get("check") else mine
            if path.endswith("/p1/faces"):
                at, n = int(q["from"][0]), int(q["limit"][0])
                return say({"total": len(of), "from": at, "sort": q["sort"][0], "version": str(len(srv.done)), "faces": [face(f) for f in of[at:at + n]]})
            if path.endswith("/p1"):
                photos = [{"id": f"pic{f - 1000}", "name": f"pic{f - 1000}.jpg", "folder": "ada", "media": "image/jpeg", "size": 9, "modified": 5,
                           "state": "ready", "v": f"v{f - 1000}", "taken": "2024-05-01T10:00:00", "width": 300, "height": 300, "starred": False} for f in mine]
                return say({"id": "p1", "name": "Sam", "waiting": 0, "faces_total": len(mine), "photos_total": len(mine),
                            "to_check": sum(not srv.at[f][1] for f in mine), "sure_line": 60, "version": str(len(srv.done)), "cover": face(mine[-1]),
                            "faces": [face(f) for f in mine], "photos": photos})
            say({"on": True, "can_toggle": True, "missing": [], "progress": {"done": N, "all": N, "faces": N},
                 "people": [{"id": "p1", "name": "Sam", "count": len(mine), "cover": face(mine[-1])}], "groups": [], "groups_total": 0, "questions": [],
                 "questions_total": 0, "ignored": [], "notfaces": []})

        with Session(br, base=base, theme=theme) as s:
            s.pg.set_viewport_size({"width": 1440, "height": 900})
            tag = f"{br}-{theme}"
            tg = lambda: s.snapshot("targets") or {}
            pp = lambda: s.snapshot("home.photos.people") or {}
            note = lambda: (pp().get("fix") or {}).get("note")
            pic = lambda route: route.fulfill(status=200, content_type="image/png", body=pngs[sum(route.request.url.encode()) % 20])
            with s.setup("Sam's page"):
                s.pg.route("**/api/photos/people**", answer)
                s.pg.route("**/api/photos/people/**", answer)
                s.pg.route("**/api/photos/face/**", pic)
                s.pg.route("**/api/photos/thumb/**", pic)
                s.sign_in("ada")
                s.open("drive", tab="photos")
                wait_target(s, "People", 40)
                click_target(s, "People")
                wait_target(s, "person:0", 30)
                click_target(s, "person:0")
            total = lambda: (pp().get("page") or {}).get("faces_total")

            def says(want, name):
                return rec(f"{tag}: {name}: the bar says \"{want}\"", s.wait_for(lambda: note() == want, 10), note())

            def agree(n, name):
                rec(f"{tag}: {name}: {n} faces on the server and on the page", s.wait_for(lambda: len(srv.sams()) == n == total(), 15), (len(srv.sams()), total()))

            def faces_tab():
                click_target(s, f"tab:Faces {total():,}")
                wait_target(s, "face:0", 20)

            def hide(*idx):
                click_target(s, "people:select-faces")
                for i in idx:
                    wait_target(s, f"people:face-select:{i}", 10)
                    click_target(s, f"people:face-select:{i}")
                click_target(s, "people:select-more")
                wait_target(s, "people:hide-selected", 5)
                click_target(s, "people:hide-selected")
                wait_target(s, "message-bar:action", 10)
                return dict(srv.at)

            s.wait_for(lambda: total() == N, 30)
            faces_tab()
            was = dict(srv.at)
            hide(0, 1)
            says("Hid 2 faces.", "Hide")
            agree(N - 2, "Hide")
            click_target(s, "message-bar:action")
            says("Undone.", "Undo")
            agree(N, "Undo")
            rec(f"{tag}: every face is exactly as it was", srv.at == was, srv.at)
            s.shot(f"{tag}-undone")

            hold["on"] = True
            hide(2)
            click_target(s, "message-bar:action")
            says("Undone.", "Undo before the answer")
            hold["on"] = False
            for route, act, b in held:
                code, v = srv.act(act, b)
                route.fulfill(status=code, content_type="application/json", body=json.dumps(v))
            time.sleep(1.5)
            rec(f"{tag}: the late press changed nothing", bool(held) and srv.at == was, srv.at)
            agree(N, "after the late answer")

            hide(0, 1)
            s.wait_for(lambda: len(srv.sams()) == N - 2, 10)
            moved = next(f for f in srv.at if srv.at[f][0] == "ignore")
            srv.at[moved] = ("Bo", True)  # somebody else says who it is
            click_target(s, "message-bar:action")
            says("Undone for 1 face. 1 face had changed since and was left alone.", "one moved on")
            s.shot(f"{tag}-left-alone")
            agree(N - 1, "one moved on")
            rec(f"{tag}: it stays with Bo", srv.at[moved] == ("Bo", True), srv.at[moved])

            was = dict(srv.at)
            hide(0)
            s.wait_for(lambda: len(srv.sams()) == N - 2, 10)
            srv.refuse = 1
            click_target(s, "message-bar:action")
            says("Couldn't undo: couldn't save.", "refused")
            s.shot(f"{tag}-refused")
            agree(N - 2, "refused")
            click_target(s, "message-bar:action")
            says("Undone.", "pressed again")
            agree(N - 1, "pressed again")
            rec(f"{tag}: as it was", srv.at == was, srv.at)

            click_target(s, "people:to-check")
            wait_target(s, "people:select-faces", 10)
            before = sum(not c for _, c in srv.at.values())
            click_target(s, "people:select-faces")
            wait_target(s, "people:face-select:0", 10)
            click_target(s, "people:face-select:0")
            click_target(s, "people:confirm-selected")
            says("Confirmed 1 face as Sam.", "Yes")
            s.wait_for(lambda: srv.at != was, 10)
            rec(f"{tag}: Yes: one fewer to check", sum(not c for _, c in srv.at.values()) == before - 1, before)
            click_target(s, "message-bar:action")
            says("Undone.", "Undo of Yes")
            rec(f"{tag}: to check again", srv.at == was, srv.at)

            time.sleep(1)
            wait_target(s, "people:select-faces", 10)
            click_target(s, "people:select-faces")
            wait_target(s, "people:face-select:0", 10)
            click_target(s, "people:face-select:0")
            click_target(s, "people:confirm-selected")
            says("Confirmed 1 face as Sam.", "Yes again")
            s.wait_for(lambda: srv.at != was, 10)
            srv.keep_yes, was = True, dict(srv.at)
            click_target(s, "message-bar:action")
            says('Nothing was undone: only this Yes still says that it is Sam. "Not Sam…" takes the face out.', "a Yes that stays")
            s.shot(f"{tag}-yes-stays")
            rec(f"{tag}: the Yes stays", srv.at == was and not srv.keep_yes, srv.at)

            time.sleep(1)
            click_target(s, f"tab:Photos {(pp().get('page') or {}).get('photos_total'):,}")
            wait_target(s, "photos:tile:0", 20)
            s.pg.evaluate("async () => await starsheets.wait(starsheets.run('home:photos:select', {indexes: [0, 1]}))")
            wait_target(s, "photos:sel:more", 10)
            click_target(s, "photos:sel:more")
            wait_target(s, "people:photos-not", 10)
            click_target(s, "people:photos-not")
            wait_target(s, "people:remove-name", 10)
            click_target(s, "people:remove-name")
            s.pg.keyboard.type("Theo", delay=40)
            s.wait_for(lambda: (pp().get("fix") or {}).get("name") == "Theo", 5)
            click_target(s, "people:remove-yes")
            says("Moved Sam's face in 2 pictures to Theo.", "Photos tab")
            agree(N - 3, "Photos tab")
            click_target(s, "message-bar:action")
            says("Undone.", "Photos tab Undo")
            agree(N - 1, "Photos tab Undo")
            rec(f"{tag}: Photos tab: exactly as it was", srv.at == was, srv.at)
            s.shot(f"{tag}-photos")

            faces_tab()
            hide(0)
            s.wait_for(lambda: len(srv.sams()) == N - 2, 10)
            agree(N - 2, "the last Hide")
            srv.done.clear()  # the server's index was made again: it no longer knows the press
            click_target(s, "message-bar:action")
            says("Nothing was undone: the server no longer knows that change.", "forgotten")
            agree(N - 2, "forgotten")
            s.shot(f"{tag}-forgotten")

    for theme in ("dark", "light"):
        run(theme)
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
