#!/usr/bin/env python3
"""Real-input check of card 607: a person's page has the normal photo actions.
Usage: card607_person_actions_input.py [URL] [--browser chromium|firefox]   (or through starbase-browser-kit / sb-run-script)

As bob, with the 16 seeded portraits: once on a named person and once on a group without a name.
Photos tab: tick two pictures; the bar is All photos' own; Download gives a zip with exactly those two; Add to album > New album
holds exactly those; Favourite stars exactly those (also after the page is read again); Move to bin takes exactly those (tiles,
"Photos N" and the server agree) and Undo brings exactly those back without leaving the page; "NAME isn't in these…" is under More.
Faces tab: tick two faces; "Their pictures" has Add to album, Favourite, Download, Share and no bin; Download and Add to album
take exactly the pictures those faces are in; the ticked faces stay ticked when Esc closes the album dialog.
Last, a picture both persons are in (made here from two portraits): ticked on the first page, it is not ticked on the second one,
and Delete there bins nothing (the server's own Bin is asked); ticked on the second page, Delete bins exactly that one.
Exit 0 pass, 1 FAIL, 3 INVALID (the test could not be set up)."""
import base64, io, json, os, sys, time, zipfile
from urllib.parse import quote

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
NEEDS = {"binds": [], "seed": "people", "features": ["ml"], "users": ["ada", "bob"]}
J = {"content-type": "application/json"}


def main():
    from starbase_ui import Session, click_target, wait_target

    a = sys.argv[1:]
    base = next((x for x in a if x.startswith("http")), None)
    browser = a[a.index("--browser") + 1] if "--browser" in a else None
    res = []

    def rec(name, ok, detail=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + name + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
        return bool(ok)

    with Session(browser, base=base) as s:
        ph = lambda: s.snapshot("home.photos") or {}
        pp = lambda: ph().get("people") or {}
        pg = lambda: pp().get("page") or {}
        tg = lambda: s.snapshot("targets") or {}
        picked = lambda: sorted((ph().get("albums") or {}).get("selected") or [])

        def api(path, body=None, ok=(200,)):
            r = s.ctx.request.get(s.base + path) if body is None else s.ctx.request.post(s.base + path, data=json.dumps(body), headers=J)
            if r.status not in ok:
                raise RuntimeError(f"{path} answered {r.status}: {r.text()[:200]}")
            return r.json()

        def person(key):
            return api(f"/api/photos/people/{key}")

        def ids_of(key):
            return sorted(p["id"] for p in person(key)["photos"])

        with s.setup("bob's portraits, one person named"):
            s.sign_in("bob")
            seen = api("/api/photos/people")
            named = next((p for p in seen["people"] if p["name"] == "Ann607"), None)
            groups = sorted(seen["groups"], key=lambda g: -g["count"])
            if named is None:
                # The seed's groups are small (three pictures at most): two of them joined make each page.
                s.need(len(groups) >= 4 and groups[3]["count"] >= 2, "four groups of two or more portraits", [g["count"] for g in groups])
                joined = [api("/api/photos/people/merge", {"ids": [groups[i + 1]["id"]], "into": groups[i]["id"]})["person"] for i in (0, 2)]
                api(f"/api/photos/people/{joined[0]}/name", {"name": "Ann607"})
                seen = api("/api/photos/people")
                named = next(p for p in seen["people"] if p["name"] == "Ann607")
                groups = sorted(seen["groups"] + [p for p in seen["people"] if not p["name"]], key=lambda g: -g["count"])
            s.need(named["count"] >= 3 and groups and groups[0]["count"] >= 3, "a named person and a group, three pictures each",
                   (named, groups[:2]))
            for p in person(named["id"])["photos"] + person(groups[0]["id"])["photos"]:
                s.ctx.request.post(s.base + f"/api/files/{p['id']}/star", data='{"on":false}', headers=J)
            s.open("drive", tab="photos")
            wait_target(s, "People")

        def go(c, tab):
            """The page of card `c`, on its Photos or Faces tab."""
            if "people:back" in tg():
                click_target(s, "people:back")
            if not any(k.startswith("person:") for k in tg()):
                click_target(s, "People")
            pos = lambda: next((k for k, x in enumerate((pp().get("named") or []) + (pp().get("groups") or [])) if x["id"] == c["id"]), None)
            s.need(s.wait_for(lambda: pos() is not None, 40), "the person is on the list")
            click_target(s, f"person:{pos()}")
            s.need(s.wait_for(lambda: pg().get("faces_total") and "photos:tile:0" in tg(), 40), "the person's page is open")
            if tab == "Faces":
                click_target(s, f"tab:Faces {pg()['faces_total']}")
                s.need(s.wait_for(lambda: pg().get("held") == pg().get("total") and "face:0" in tg(), 40), "the faces are here")

        def tick(n):
            """The first `n` pictures ticked; their (id, name)."""
            if picked():
                s.key("Escape")
            for i in range(n):
                click_target(s, f"photos:tile:{i}", ctrl=True)
            want = [(p["id"], p["name"]) for p in ph()["items"][:n]]
            s.need(picked() == sorted(i for i, _ in want), f"{n} pictures ticked", (picked(), want))
            return want

        def zip_is(click, want, what):
            """`click` downloads one zip that holds exactly `want`, byte for byte."""
            with s.pg.expect_download(timeout=40000) as d:
                click()
            z = zipfile.ZipFile(io.BytesIO(open(d.value.path(), "rb").read()))
            got = {os.path.basename(n): z.read(n) for n in z.namelist() if not n.endswith("/")}
            real = {n: s.ctx.request.get(s.base + f"/api/files/{i}").body() for i, n in want}
            rec(what, got == real, (sorted(got), sorted(real)))

        def to_new_album(click, want, what):
            """`click` opens Add to album; a new album made there holds exactly `want`."""
            name = f"A607 {int(time.time() * 1000)}"
            click()
            if not rec(f"{what}: the dialog opens", s.wait_for(lambda: (ph().get("pick") or {}).get("dialog"), 10)):
                return
            s.key("Enter")  # the first row: New album
            s.need(s.wait_for(lambda: ph()["pick"]["dialog"]["naming"], 10), "the new album's name box")
            s.pg.keyboard.type(name, delay=20)
            s.need(s.wait_for(lambda: ph()["pick"]["dialog"]["text"] == name, 10), "the name is typed")
            s.key("Enter")
            al = s.wait_for(lambda: next((x for x in api("/api/photos/albums")["albums"] if x["name"] == name), None), 20)
            held = sorted(p["id"] for p in api(f"/api/photos/albums/{al['id']}")["photos"]) if al else None
            rec(f"{what} holds exactly those", held == sorted(i for i, _ in want), (held, want))

        def photos_tab(c, tag):
            go(c, "Photos")
            before = ids_of(c["id"])
            want = tick(2)
            s.shot(f"{tag}-photos-bar")
            rows = [f"photos:sel:{x}" for x in ("add-to-album", "favourite", "download", "move-to-bin", "more")]
            if not rec(f"{tag}: the bar of All photos", all(r in tg() for r in rows), sorted(k for k in tg() if ":sel" in k or "people:" in k)):
                return
            zip_is(lambda: click_target(s, "photos:sel:download"), want, f"{tag}: Download is a zip of exactly those")
            rec(f"{tag}: they stay ticked after Download", picked() == sorted(i for i, _ in want), picked())
            click_target(s, "photos:sel:more")
            rec(f"{tag}: '… isn't in these…' is under More", s.wait_for(lambda: "people:photos-not" in tg(), 10))
            s.shot(f"{tag}-photos-menu")
            click_target(s, "people:photos-not")
            rec(f"{tag}: it asks first", s.wait_for(lambda: "people:remove-yes" in tg() and pp()["fix"]["dialog_photos"], 10))
            click_target(s, "people:remove-cancel")
            to_new_album(lambda: click_target(s, "photos:sel:add-to-album"), want, f"{tag}: the new album")
            want = tick(2)
            ids = sorted(i for i, _ in want)
            click_target(s, "photos:sel:favourite")
            starred = lambda: sorted(p["id"] for p in ph()["items"] if p["starred"])
            rec(f"{tag}: exactly those are starred", s.wait_for(lambda: starred() == ids, 10), starred())
            time.sleep(1)
            go(c, "Photos")
            rec(f"{tag}: and still are when the page is read again", s.wait_for(lambda: starred() == ids, 15), starred())
            want = tick(2)
            ids = sorted(i for i, _ in want)
            left = [i for i in before if i not in ids]
            shown = lambda: sorted(p["id"] for p in ph()["items"])
            click_target(s, "photos:sel:move-to-bin")
            rec(f"{tag}: exactly those leave the page", s.wait_for(lambda: shown() == left and pg()["photos_total"] == len(left), 10),
                (shown(), left, pg().get("photos_total")))
            rec(f"{tag}: and the server", s.wait_for(lambda: ids_of(c["id"]) == left, 20), left)
            time.sleep(4)  # a late answer must not bring them back
            rec(f"{tag}: they stay gone", shown() == left, shown())
            wait_target(s, "message-bar:action", 5)
            click_target(s, "message-bar:action")
            rec(f"{tag}: Undo brings exactly those back on the page", s.wait_for(lambda: shown() == before and pg()["photos_total"] == len(before), 30),
                (shown(), before, pg().get("photos_total")))
            rec(f"{tag}: and on the server", ids_of(c["id"]) == before)

        def faces_tab(c, tag):
            go(c, "Faces")
            click_target(s, "people:select-faces")
            for i in range(2):
                click_target(s, f"people:face-select:{i}")
            faces = sorted(pp().get("selected") or [])
            s.need(len(faces) == 2, "two faces ticked", faces)
            p = person(c["id"])
            of = {f["face"]: f["id"] for f in p["faces"]}
            names = {x["id"]: x["name"] for x in p["photos"]}
            want = [(i, names[i]) for i in sorted({of[f] for f in faces})]
            s.need(len(want) == 2, "they are in two pictures", want)
            s.shot(f"{tag}-faces-bar")
            if not rec(f"{tag}: the faces bar has Their pictures", "people:faces-pictures" in tg(), sorted(k for k in tg() if "people:" in k)):
                return

            def menu(row):
                click_target(s, "people:faces-pictures")
                wait_target(s, row, 10)

            menu("people:pics-download")
            rows = sorted(k for k in tg() if k.startswith("people:pics-"))
            rec(f"{tag}: four actions and no bin", rows == ["people:pics-add-to-album", "people:pics-download", "people:pics-favourite", "people:pics-share"], rows)
            s.shot(f"{tag}-faces-menu")
            zip_is(lambda: click_target(s, "people:pics-download"), want, f"{tag}: Download is a zip of exactly their pictures")
            menu("people:pics-add-to-album")
            click_target(s, "people:pics-add-to-album")
            s.need(s.wait_for(lambda: ph()["pick"]["dialog"], 10), "Add to album opens")
            s.key("Escape")
            s.wait_for(lambda: not ph()["pick"]["dialog"], 5)
            if ph()["pick"]["dialog"]:
                s.key("Escape")  # the first one only left the search box
            rec(f"{tag}: Esc closes the dialog, the faces stay ticked", not ph()["pick"]["dialog"] and sorted(pp()["selected"]) == faces, pp()["selected"])
            menu("people:pics-add-to-album")
            to_new_album(lambda: click_target(s, "people:pics-add-to-album"), want, f"{tag}: the faces' album")

        def picture_of_both(a, b):
            """Two portraits side by side as one new picture; its id, once the server lists it for both persons."""
            pa, pb = person(a["id"])["photos"][0], person(b["id"])["photos"][0]
            data = s.pg.evaluate("""async (urls) => {
                const im = await Promise.all(urls.map(u => new Promise((ok, no) => {
                    const i = new Image(); i.onload = () => ok(i); i.onerror = () => no('no picture'); i.src = u; })));
                const h = 900, w = im.map(i => Math.round(i.naturalWidth * h / i.naturalHeight));
                const c = document.createElement('canvas'); c.width = w[0] + w[1]; c.height = h;
                const g = c.getContext('2d'); g.drawImage(im[0], 0, 0, w[0], h); g.drawImage(im[1], w[0], 0, w[1], h);
                return c.toDataURL('image/jpeg', 0.95).split(',')[1]; }""", [f"/api/files/{p['id']}" for p in (pa, pb)])
            name = f"both-{int(time.time() * 1000)}.jpg"
            r = s.ctx.request.post(s.base + f"/api/files?folder={quote(pa['folder'])}&name={name}&as_is=1", data=base64.b64decode(data))
            s.need(r.status in (200, 201), "the picture of both is stored", (r.status, r.text()[:200]))
            new = r.json()["id"]
            s.need(s.wait_for(lambda: new in ids_of(a["id"]) and new in ids_of(b["id"]), 180, 2), "the server lists it for both persons",
                   api(f"/api/photos/faces/{new}"))
            return new

        def both_page(a, b):
            with s.setup("a picture both are in"):
                new = picture_of_both(a, b)
            in_bin = lambda: sorted(x["name"] for x in api("/api/bin"))

            def tick_it():
                at = next(i for i, p in enumerate(ph()["items"]) if p["id"] == new)
                click_target(s, f"photos:tile:{at}", ctrl=True)
                s.need(picked() == [new], "the picture of both is ticked, alone", picked())

            go(a, "Photos")
            tick_it()
            bin0, hers = in_bin(), ids_of(b["id"])
            go(b, "Photos")
            s.need(new in [p["id"] for p in ph()["items"]], "it is on the other person's page too")
            clean = rec("both: nothing is ticked on the other person's page", picked() == [] and "photos:sel:move-to-bin" not in tg(), picked())
            s.shot("both-other-page")
            s.key("Delete")
            time.sleep(3)
            rec("both: Delete there bins nothing (the server's Bin)", in_bin() == bin0 and ids_of(b["id"]) == hers, len(in_bin()) - len(bin0))
            if not clean:
                return
            tick_it()
            s.key("Delete")
            more = lambda: [x for x in in_bin() if x not in bin0]
            rec("both: ticked on this page, Delete bins exactly that one", s.wait_for(lambda: len(more()) == 1 and ids_of(b["id"]) == [i for i in hers if i != new], 20), more())

        for c, tag in ((named, "named"), (groups[0], "group")):
            photos_tab(c, tag)
            faces_tab(c, tag)
        both_page(named, groups[0])
        # Smoke: the app still scrolls and types.
        s.pg.mouse.move(700, 500)
        s.pg.mouse.wheel(0, 300)
        go(named, "Photos")
        click_target(s, "people:title")
        s.pg.keyboard.type("x")
        rec("smoke: typing into the name", s.wait_for(lambda: pp().get("editing") is not None, 5))
        s.key("Escape")
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
