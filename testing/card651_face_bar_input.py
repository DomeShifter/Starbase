#!/usr/bin/env python3
"""Real-input check of card 651: the bar over ticked faces on a person's page. Usage:
card651_face_bar_input.py [URL] [--browser chromium|firefox]   (through starbase-browser-kit / sb-run-script)
The people are made up: the page's People calls are answered here, with drawn faces ("Sam", 150 faces, 40 to check), so no seed
or face model is needed; what is asked of the server is read from the page's own calls. (cards 240, 255, 280 and 607 have the real server.)
At 640 and 1440 wide, light and dark: the bar is Not Sam…, Yes, three dots, Cancel, inside the window; a picture of every tooltip;
Select all on screen ticks exactly the faces that can be clicked now, also after a scroll; Hide sends exactly the ticked faces; Esc closes the
dots, then clears the ticks, then leaves the faces to check. Last with a finger: a tap opens the dots, which explain themselves.
Exit 0 pass, 1 FAIL, 3 INVALID."""
import json, os, struct, sys, time, zlib
from urllib.parse import parse_qs, urlparse

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
NEEDS = {"binds": [], "users": ["ada"]}
N, CHECK = 150, 40


def drawn_face(k):
    """A cartoon face as a PNG (nobody's)."""
    skin = [(241, 205, 170), (198, 142, 102), (120, 80, 56), (226, 178, 140)][k % 4]
    hair = [(60, 40, 30), (190, 140, 60), (30, 30, 34), (150, 70, 40), (170, 170, 175)][k % 5]
    back = [(120, 160, 190), (150, 180, 140), (200, 170, 130), (170, 150, 190)][(k // 3) % 4]
    n, rows = 96, []
    for y in range(n):
        row = bytearray(b"\0")
        for x in range(n):
            u, v = (x - 48) / 48, (y - 50) / 48
            c = back
            if (u / 0.62) ** 2 + ((v + 0.12) / 0.78) ** 2 < 1: c = hair
            if (u / 0.52) ** 2 + ((v - 0.06) / 0.64) ** 2 < 1 and v > -0.38 + 0.1 * (k % 3): c = skin
            if (abs(u) - 0.2) ** 2 + (v + 0.04) ** 2 < 0.004: c = (30, 30, 30)
            if abs(v - 0.34 - (0.5 - k % 2) * u * u) < 0.03 and abs(u) < 0.2: c = (140, 50, 50)
            row += bytes(c)
        rows.append(bytes(row))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", n, n, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"".join(rows))) + chunk(b"IEND", b"")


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

    faces = [{"face": 1000 + i, "id": f"pic{i}", "v": f"v{i}", "box": [0.1, 0.1, 0.8, 0.8], "suggest": None, "grp": None, "sure": 30 if i < CHECK else 95}
             for i in range(N)]
    photos = [{"id": f"pic{i}", "name": f"pic{i}.jpg", "folder": "ada", "media": "image/jpeg", "size": 9, "modified": 5, "state": "ready", "v": f"v{i}",
               "taken": "2024-05-01T10:00:00", "width": 300, "height": 300, "starred": False} for i in range(N)]
    sent = []

    def answer(route):
        u, req = urlparse(route.request.url), route.request
        q, path = parse_qs(u.query), u.path
        say = lambda v: route.fulfill(status=200, content_type="application/json", body=json.dumps(v))
        if req.method == "POST":
            sent.append((path.rsplit("/", 1)[1], json.loads(req.post_data or "{}")))
            return say({"id": "p1", "changed": 1})
        if path.endswith("/p1/faces"):
            of = faces[:CHECK] if q.get("check") else faces
            at, n = int(q["from"][0]), int(q["limit"][0])
            return say({"total": len(of), "from": at, "sort": q["sort"][0], "version": "a", "faces": of[at:at + n]})
        if path.endswith("/p1"):
            return say({"id": "p1", "name": "Sam", "waiting": 0, "faces_total": N, "photos_total": N, "to_check": CHECK, "sure_line": 60, "version": "a",
                        "cover": faces[-1], "faces": faces, "photos": photos})
        say({"on": True, "can_toggle": True, "missing": [], "progress": {"done": N, "all": N, "faces": N},
             "people": [{"id": "p1", "name": "Sam", "count": N, "cover": faces[-1]}], "groups": [], "groups_total": 0, "questions": [],
             "questions_total": 0, "ignored": [], "notfaces": []})

    def picture(route):
        d = route.request.url.split("?")[0].split("pic")[-1].split("/")[0]
        route.fulfill(status=200, content_type="image/png", body=pngs[int(d if d.isdigit() else 0) % len(pngs)])

    def run(theme, w, touch=False):
        tag = f"{br}-{theme}-{w}" + ("-touch" if touch else "")
        with Session(br, base=base, theme=theme) as s:
            if touch:
                s.ctx = s.b.new_context(viewport={"width": 1280, "height": 800}, has_touch=True, color_scheme=theme)
                s.pg = s.ctx.new_page()
                s.theme = None
            pp = lambda: s.snapshot("home.photos.people") or {}
            tg = lambda: s.snapshot("targets") or {}
            picked = lambda: sorted(pp().get("selected") or [])
            in_view = lambda: sorted(1000 + int(k[5:]) for k in tg() if k.startswith("face:") and k[5:].isdigit())
            with s.setup("Sam's page"):
                s.pg.route("**/api/photos/people**", answer)
                s.pg.route("**/api/photos/people/**", answer)
                s.pg.route("**/api/photos/thumb/**", picture)
                s.sign_in("ada")
                s.open("drive", tab="photos")
                click_target(s, "People")
                click_target(s, "person:0")
                wait_target(s, "people:to-check", 30)
                s.pg.set_viewport_size({"width": w, "height": 800})  # (narrow: People is behind a menu, so opened first)
                time.sleep(2)
                click_target(s, "people:to-check")
                s.need(s.wait_for(lambda: (pp().get("page") or {}).get("held") and "face:0" in tg(), 30), "the faces to check are here", pp().get("page"))

            def hover(t, name):
                x, y = tg()[t]
                s.pg.mouse.move(x - 3, y)
                s.pg.mouse.move(x, y, steps=4)
                time.sleep(1.5)
                s.shot(f"{tag}-tip-{name}")

            click_target(s, "people:face-select:0")
            if touch:
                s.pg.touchscreen.tap(*tg()["people:select-more"])
                rec(f"{tag}: a tap opens the dots", s.wait_for(lambda: "people:hide-selected" in tg(), 5))
                time.sleep(1)
                s.shot(f"{tag}-dots")
                s.pg.touchscreen.tap(*tg()["people:hide-selected"])
                rec(f"{tag}: a tap on Hide hides the ticked face", s.wait_for(lambda: any(act == "ignore" and b["faces"] == [1000] for act, b in sent), 5), sent)
                sent.clear()
                return
            bar = ["people:remove-selected", "people:confirm-selected", "people:select-more", "people:select-cancel"]
            t = tg()
            at = [t.get(k) for k in bar]
            rec(f"{tag}: four buttons, inside the window", all(at) and all(0 < p[0] < w for p in at), at)
            rec(f"{tag}: nothing else on the bar", not [k for k in ("people:select-next", "people:faces-pictures", "people:confirm-all", "people:hide-selected") if k in t], sorted(t))
            for k, name in zip(bar, ("not", "yes", "dots", "cancel")):
                hover(k, name)
            click_target(s, "people:select-more")
            wait_target(s, "people:select-shown", 5)
            for k in ("notface-selected", "hide-selected", "select-shown"):
                hover(f"people:{k}", k)
            s.key("Escape")
            rec(f"{tag}: Esc closes only the dots", s.wait_for(lambda: "people:hide-selected" not in tg(), 5) and picked() == [1000], picked())

            def on_screen(what):
                s.pg.mouse.move(5, 5)
                time.sleep(0.8)
                want = in_view()
                click_target(s, "people:select-more")
                wait_target(s, "people:select-shown", 5)
                click_target(s, "people:select-shown")
                s.wait_for(lambda: len(picked()) >= len(want), 5)
                got = picked()
                rec(f"{tag}: Select all on screen, {what}", 3 < len(want) < N and got == want, (len(got), len(want), got[:3], want[:3]))
                s.shot(f"{tag}-all-{what.replace(' ', '-')}")

            on_screen("at the top")
            s.key("Escape")
            rec(f"{tag}: Esc clears the ticks and stays with the faces to check", s.wait_for(lambda: not picked(), 5) and pp()["page"]["check"], pp().get("page"))
            s.key("Escape")
            rec(f"{tag}: the next Esc shows all faces", s.wait_for(lambda: not pp()["page"]["check"] and pp()["page"]["held"] == N, 10), pp().get("page"))
            s.pg.mouse.move(*tg()["people:faces-grid"])
            for _ in range(3):
                s.pg.mouse.wheel(0, 170)
                time.sleep(0.5)
            click_target(s, "people:select-faces")
            on_screen("after a scroll")
            first = in_view()[0] - 1000
            s.click_xy(*tg()[f"face:{first}"], button=3)
            rec(f"{tag}: right-click has the same rows", s.wait_for(lambda: {"people:ctx-notface", "people:ctx-ignore"} <= set(tg()), 5))
            hover("people:ctx-ignore", "right-click")
            s.key("Escape")
            s.wait_for(lambda: "people:ctx-ignore" not in tg(), 5)
            ticked = picked()
            click_target(s, "people:select-more")
            wait_target(s, "people:hide-selected", 5)
            click_target(s, "people:hide-selected")
            rec(f"{tag}: Hide asks for exactly the ticked faces", s.wait_for(lambda: any(act == "ignore" and b["faces"] == ticked for act, b in sent), 10) and len(ticked) > 3, (sent[-1:], len(ticked)))
            sent.clear()
            click_target(s, "people:more")
            wait_target(s, "people:menu-hide", 5)
            rec(f"{tag}: the page's menu has no Check faces", "people:menu-rename" in tg() and "people:menu-not" not in tg())
            s.shot(f"{tag}-page-menu")

    for theme in ("dark", "light"):
        for w in (1440, 640):
            run(theme, w)
    run("dark", 640, touch=True)
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
