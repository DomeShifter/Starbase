"""Real-input check, card 97 slice 2 (Photos editor: Light > Curve).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set greys
Run: card97_curve_input.py <URL> --browser chromium|firefox [--testn N] [--size 1280x720]
Checks: Light shows Sliders / Curve; a real click on Curve shows the channel switch, the box, the readout and Reset;
a real click on the line adds a point, a real drag lifts it: the mid grey brightens on screen and pure black / white
do not (pixel check); Red: a drag changes only red on screen; a real double-click removes the point; Reset curve
with Undo (Ctrl+Z); the rail and the switch show the change dot; Save, close, reopen keeps the curve; the Colour
and Light panels need no scroll (panelOverflow <= 0). SMOKE: click into the picture, type a key, wheel-scroll the
panel, each asserted. Shots: <browser>-<size>-c97c-N-*."""
import os, struct, subprocess, sys, time, zlib
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def arg(a, k, d=None):
    return a[a.index(k) + 1] if k in a else d


def png_rgb(data):
    """Decode an 8-bit RGB/RGBA PNG (what the browser screenshot gives) to (w, h, rows of bytes, bpp)."""
    pos, idat, w = 8, b"", 0
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and ctype in (2, 6), (depth, ctype)
            bpp = 3 if ctype == 2 else 4
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    raw, stride, rows, prev = zlib.decompress(idat), w * bpp, [], bytearray(w * bpp)
    for y in range(h):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b, c = prev[i], (prev[i - bpp] if i >= bpp else 0)
            if f == 1: line[i] = (line[i] + a) & 255
            elif f == 2: line[i] = (line[i] + b) & 255
            elif f == 3: line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line); prev = line
    return w, h, rows, bpp


def avg(img, x, y, r=3):
    """Mean colour of a (2r+1)^2 box around viewport point (x, y)."""
    w, h, rows, bpp = img
    acc = [0, 0, 0]
    pts = [(xx, yy) for yy in range(int(y) - r, int(y) + r + 1) for xx in range(int(x) - r, int(x) + r + 1)]
    for xx, yy in pts:
        px = rows[min(max(yy, 0), h - 1)][min(max(xx, 0), w - 1) * bpp:]
        for k in range(3): acc[k] += px[k]
    return [v / len(pts) for v in acc]


def calibrate(S):
    """Pin S.origin() to where the viewport really is on screen: a resized (emulated) Chromium
    viewport makes screenX/outerWidth lie, so move the real pointer and read where the page saw it."""
    S.pg.bring_to_front()
    S.pg.evaluate("window.__c97xy = null; addEventListener('mousemove', e => { window.__c97xy = [e.screenX - e.clientX, e.screenY - e.clientY, e.clientX, e.clientY]; })")
    for sx, sy in ((400, 400), (420, 410)):
        subprocess.run(["xdotool", "mousemove", str(sx), str(sy)], check=True); time.sleep(0.4)
    xy = S.pg.evaluate("window.__c97xy")
    if not xy:
        raise SystemExit("FAIL calibrate: the page saw no pointer move")
    ox, oy = 420 - xy[2], 410 - xy[3]
    print(f"origin {ox},{oy} (kit said {S.origin()})", flush=True)
    S.origin = lambda: (S.pg.bring_to_front(), (ox, oy))[1]


def main():
    a = sys.argv[1:]
    if "--remote" not in a:  # ship to the browser box, run there, pull shots back
        sys.exit(ui.ship_and_run(__file__, a, "/tmp/card97-curve", shots_to=os.path.expanduser("~/.cache/starbase-shots/e97b")))
    base = next(x for x in a if x.startswith("http"))
    br = arg(a, "--browser", "chromium")
    testn = arg(a, "--testn")
    size = arg(a, "--size", "1280x720")
    folder = arg(a, "--folder", "ada/seed-greys")  # the chain seeds a fresh folder per run
    print("FOLDER", folder, flush=True)
    p = f"{br}-{size}-c97c"
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    kw = {"base": base}
    if testn:
        kw["testn"] = int(testn)
    S = ui.Session(br, **kw)
    w, h = (int(v) for v in size.split("x"))
    S.pg.set_viewport_size({"width": w, "height": h})
    S.sign_in("ada")
    iw, ih = S.pg.evaluate("[innerWidth, innerHeight]")
    rec(f"viewport is {w}x{h}", (iw, ih) == (w, h), f"{iw}x{ih}")
    calibrate(S)

    def ed():
        return (S.snapshot("home.photos") or {}).get("photo_edit") or {}

    def tgt(n):
        return (S.snapshot("targets") or {}).get(n)

    def sz(n):
        return (S.snapshot("target_sizes") or {}).get(n) or [0, 0]

    def cur():
        return ed().get("curve") or {}

    def stored():
        return (ed().get("edits") or {}).get("curve") or {}

    def box_xy(i, o):
        """Screen point of curve value (in, out) inside the box."""
        c, s = tgt("photo_edit:curve_box"), sz("photo_edit:curve_box")
        return c[0] - s[0] / 2 + s[0] * i / 255, c[1] + s[1] / 2 - s[1] * o / 255

    def drag(x0, y0, x1, y1):
        S._at(x0, y0)
        subprocess.run(["xdotool", "mousedown", "1"], check=True); time.sleep(0.2)
        for k in range(1, 9):
            S._at(x0 + (x1 - x0) * k / 8, y0 + (y1 - y0) * k / 8)
        subprocess.run(["xdotool", "mouseup", "1"], check=True); time.sleep(1.2)

    def dbl(x, y):
        S._at(x, y)
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True); time.sleep(1.2)

    S.open("drive")
    S.hook("home:folder", path=folder); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5)
    S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    # Since card 250 the Photos tab shows the whole library: go into this run's own folder first.
    S.hook("home:photos:folder", path=folder); time.sleep(2.5)
    S.wait_for(lambda: "photos:tile:0" in ((S.snapshot() or {}).get("targets") or {}), secs=40); time.sleep(3)
    # Open greys-01.jpg itself: a rerun's Save copy (newest first) would otherwise be index 0.
    names = [it.get("name") for it in (S.snapshot("home.photos") or {}).get("items") or []]
    S.hook("home:photos:open", index=names.index("greys-01.jpg") if "greys-01.jpg" in names else 0); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)

    # Colour fits without a scroll (the fix in this slice).
    S.click_text("photo_edit:tool:colour"); time.sleep(1.2)
    rec("Colour panel needs no scroll", (ed().get("panelOverflow") or 0) <= 0, str(ed().get("panelOverflow")))
    S.shot(f"{p}-1-colour")

    S.click_text("photo_edit:tool:light"); time.sleep(1)
    if stored():  # a rerun starts clean: Reset Light puts a saved curve back
        S.click_text("photo_edit:tool_reset:light"); time.sleep(1)
    rec("starts with a straight curve", not stored(), str(stored()))
    rec("Light shows Sliders / Curve", bool(tgt("photo_edit:light_mode:sliders")) and bool(tgt("photo_edit:light_mode:curve")))
    S.click_text("photo_edit:light_mode:curve"); time.sleep(1)
    rec("Curve view on", cur().get("mode") == "curve", str(cur().get("mode")))
    for t in ["photo_edit:curve_box", "photo_edit:curve_readout", "photo_edit:curve_reset"] + [
        f"photo_edit:curve_channel:{c}" for c in ("all", "red", "green", "blue")
    ]:
        rec(f"target {t}", bool(tgt(t)))
    s = sz("photo_edit:curve_box")
    rec("curve box is square and at least 160 px", abs(s[0] - s[1]) <= 1 and s[0] >= 160, str(s))
    rec("Light with Curve needs no scroll", (ed().get("panelOverflow") or 0) <= 0, str(ed().get("panelOverflow")))

    pic = tgt("photo_edit:picture")
    psz = sz("photo_edit:picture")
    dw = min(psz[0], psz[1] * 330 / 240) * 0.95
    spots = {"black": (pic[0] - dw / 3, pic[1]), "grey": (pic[0], pic[1]), "white": (pic[0] + dw / 3, pic[1])}

    def colours():
        S.pg.mouse.move(1, 1); time.sleep(0.8)
        img = png_rgb(S.pg.screenshot())
        return {k: avg(img, *xy) for k, xy in spots.items()}

    c0 = colours()
    # Click the line at in 128 (adds a point), then drag it up to out ~180.
    S.click_xy(*box_xy(128, 128)); time.sleep(0.8)
    rec("a click on the line adds a point", len(cur().get("points") or []) == 3 and cur().get("selected") == 1, str(cur()))
    x, y = box_xy(128, 128)
    _, y1 = box_xy(128, 180)
    drag(x, y, x, y1)
    pts = cur().get("points") or [[0, 0]] * 3
    rec("dragging lifts the point", len(pts) == 3 and pts[1][1] >= 165, str(pts))
    rec("readout shows in -> out", bool(tgt("photo_edit:curve_readout")) and cur().get("selected") == 1)
    c1 = colours()
    print("pixels before", {k: [round(v) for v in c] for k, c in c0.items()}, "after", {k: [round(v) for v in c] for k, c in c1.items()})
    rec("pixels: mid grey brightened", c1["grey"][1] >= c0["grey"][1] + 25, f"{c0['grey']} -> {c1['grey']}")
    rec("pixels: black and white stayed (within 4)", max(abs(a - b) for k in ("black", "white") for a, b in zip(c0[k], c1[k])) <= 4)
    rec("change dot: rail lists Curve", "curve" in str(ed()).lower() and cur().get("changed") is True)
    S.shot(f"{p}-2-all")

    # Red: drag the middle of the red line up; only red moves on screen.
    S.click_text("photo_edit:curve_channel:red"); time.sleep(1)
    rec("Red channel shown", cur().get("channel") == "red")
    x, y = box_xy(128, 128)
    _, y1 = box_xy(128, 90)
    S.click_xy(x, y); time.sleep(0.6)
    drag(x, y, x, y1)
    c2 = colours()
    g = c2["grey"]
    rec("Red curve stored", "red" in stored(), str(stored()))
    rec("pixels: red dropped, green/blue unchanged (within 4)", g[0] <= c1["grey"][0] - 15 and abs(g[1] - c1["grey"][1]) <= 4 and abs(g[2] - c1["grey"][2]) <= 4, f"{c1['grey']} -> {g}")
    S.shot(f"{p}-3-red")

    # Double-click removes the red point; Reset curve on All, then Ctrl+Z brings it back.
    pts = cur().get("points") or []
    if len(pts) == 3:
        dbl(*box_xy(*pts[1]))
    rec("double-click removes the point", "red" not in stored() and len(cur().get("points") or []) == 2, str(stored()))
    S.click_text("photo_edit:curve_channel:all"); time.sleep(1)
    S.click_text("photo_edit:curve_reset"); time.sleep(1)
    rec("Reset curve puts All back", "all" not in stored(), str(stored()))
    subprocess.run(["xdotool", "key", "ctrl+z"], check=False); time.sleep(1.2)
    rec("Undo brings the curve back", "all" in stored(), str(stored()))

    # SMOKE: click into the picture, type a key, wheel-scroll the panel.
    S.click_xy(pic[0], pic[1]); time.sleep(0.6)
    rec("smoke: click into picture keeps editor", bool(tgt("photo_edit:panel")))
    subprocess.run(["xdotool", "key", "o"], check=False); time.sleep(0.8)
    rec("smoke: typing O opens Colour", ed().get("tab") == "colour", str(ed().get("tab")))
    pan = tgt("photo_edit:panel")
    S._at(pan[0], pan[1])
    subprocess.run(["xdotool", "click", "--repeat", "4", "5"], check=True); time.sleep(0.8)
    rec("smoke: wheel over the panel handled (panel still there)", bool(tgt("photo_edit:panel")))
    subprocess.run(["xdotool", "key", "l"], check=False); time.sleep(0.8)

    # Save, close, reopen: the curve is still there.
    kept = stored()
    def _diag(tag):
        e = ed(); print("DIAG", tag, {k: e.get(k) for k in ("id","unsaved","saving","ask","error","message","writable","whyNot","foreign","loaded")}, flush=True)
        pid = e.get("id")
        if pid is not None:  # what the server holds for this photo, read straight from the API
            r = S.pg.evaluate("""async id => { const r = await fetch(location.origin + '/api/photos/edits/' + id, {credentials: 'same-origin'});
                const t = await r.text(); let e = null; try { e = JSON.parse(t).edits } catch (x) {}
                return [r.status, t.length, JSON.stringify(e)] }""", pid)
            print("DIAG", tag, "API GET edits", pid, "status", r[0], "len", r[1], "edits", (r[2] or "")[:160], flush=True)
    _diag("before save")
    S.click_text("photo_edit:save")
    rec("saved (nothing unsaved)", S.wait_for(lambda: not ed().get("unsaved"), secs=15), str(ed().get("unsaved")))
    _diag("after save")
    if tgt("photo_edit:close"):
        S.click_text("photo_edit:close"); time.sleep(1.5)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    _diag("after reopen")
    rec("reopen keeps the curve", bool(kept) and stored() == kept, f"{kept} -> {stored()}")
    S.click_text("photo_edit:tool:light"); time.sleep(1)
    S.click_text("photo_edit:light_mode:curve"); time.sleep(1)
    S.shot(f"{p}-4-end")

    # Save copy (a new picture with the curve baked in), then open it.
    S.click_text("photo_edit:copy")
    rec("Save copy dialog opens", S.wait_for(lambda: ed().get("ask") == "copy", secs=5), str(ed().get("ask")))
    S.click_text("Save copy")  # the dialog button's target is its label
    rec("Save copy made a picture", S.wait_for(lambda: bool(ed().get("copyId")), secs=30), str((ed().get("copyId"), ed().get("error"))))
    if tgt("photo_edit:open_copy"):
        S.click_text("photo_edit:open_copy"); time.sleep(3)
        rec("the copy opens", not ed() or ed().get("copyId") is None, str(list(ed().keys())[:5]))
        S.shot(f"{p}-5-copy")
    ok = all(res) and res
    print(("ALL PASS" if ok else "SOME FAIL"), f"{sum(res)}/{len(res)}")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
