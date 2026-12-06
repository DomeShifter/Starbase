"""Real-input check, card 97 slice 1 (Photos editor: Colour mix).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set sky
Run: card97_colour_mix_input.py <URL> --browser chromium|firefox [--testn N] [--size 1280x720]
Checks: Colour tool shows Colour mix (8 swatches, Pick from photo, band Reset, 3 sliders); a real click on
Pick from photo then a real click on the top of the photo picks a band and switches picking off; Esc stops
picking; a real click right of the Hue slider's middle sets that band's hue; only that band changes in the
saved edits AND on screen (pixel check: sky pixels change, skin/grey/red stay within
a small tolerance); the band's Reset puts it back and Undo brings it again; Save; close and reopen keeps the mix.
SMOKE: click into the picture, type (a key), wheel-scroll the panel, each asserted. Shots: <browser>-c97-N-*."""
import json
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


def main():
    a = sys.argv[1:]
    if "--remote" not in a:  # ship to CT105 (where Playwright lives), run there, pull shots back
        sys.exit(ui.ship_and_run(__file__, a, "/tmp/card97-mix", shots_to=os.path.expanduser("~/.cache/starbase-shots/e97a")))
    base = next(x for x in a if x.startswith("http"))
    br = arg(a, "--browser", "chromium")
    testn = arg(a, "--testn")
    size = arg(a, "--size", "1280x720")
    folder = arg(a, "--folder", "ada/seed-sky")  # the chain seeds a fresh folder per run
    print("FOLDER", folder, flush=True)
    p = f"{br}-{size}-c97"
    res = []

    def rec(n, ok, d=""):
        res.append(ok)
        print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    kw = {"base": base}
    if testn:
        kw["testn"] = int(testn)
    S = ui.Session(br, **kw)
    S.sign_in("ada")

    def ed():
        return (S.snapshot("home.photos") or {}).get("photo_edit") or {}

    def tgt(n):
        return (S.snapshot("targets") or {}).get(n)

    def sz(n):
        return (S.snapshot("target_sizes") or {}).get(n) or [0, 0]

    def mix():
        return (ed().get("edits") or {}).get("mix") or {}

    S.open("drive")
    S.hook("home:folder", path=folder); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5)
    S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    # Since card 250 the Photos tab shows the whole library: go into the seeded folder first.
    S.hook("home:photos:folder", path=folder); time.sleep(2.5)
    # wait until the grid shows the folder (header names it) and lists its pictures, then open the first
    rec("seed-sky grid lists pictures", bool(S.wait_for(lambda: "photos:tile:0" in ((S.snapshot() or {}).get("targets") or {}), secs=40)), "")
    time.sleep(3)  # let the folder's own list replace any library list
    opened = None
    for _ in range(10):
        try:
            opened = S.hook("home:photos:open", index=0); break
        except AssertionError:
            time.sleep(2)  # grid not loaded yet
    rec("opened a picture in the seed-sky folder", opened is not None, str(opened)); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    rec("opened ada's own sky photo (writable)", ed().get("writable") is True, str(ed().get("writable")))
    S.click_text("photo_edit:tool:colour"); time.sleep(1)
    for band in list(mix()):  # a rerun starts from a clean photo: clear a mix a previous run saved
        S.click_text(f"photo_edit:mix_swatch:{band}"); time.sleep(0.5)
        S.click_text("photo_edit:mix_reset"); time.sleep(0.8)
    rec("starts with no mix", not mix(), str(mix()))
    rec("Colour tool open", ed().get("tab") == "colour", str(ed().get("tab")))
    for t in ["photo_edit:mix_pick", "photo_edit:mix_reset"] + [f"photo_edit:mix_slider:{k}" for k in ("hue", "saturation", "brightness")] + [
        f"photo_edit:mix_swatch:{k}" for k in ("red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta")
    ]:
        rec(f"target {t}", bool(tgt(t)))
    S.shot(f"{p}-1-colour")

    # Pick from photo: real click on the button, then on the top middle of the picture.
    S.click_text("photo_edit:mix_pick"); time.sleep(0.8)
    rec("picking on", ed().get("picking") is True)
    subprocess.run(["xdotool", "key", "Escape"], check=False); time.sleep(0.8)
    rec("Esc stops picking (editor stays open)", ed().get("picking") is False and bool(tgt("photo_edit:panel")))
    S.click_text("photo_edit:mix_pick"); time.sleep(0.8)
    pic = tgt("photo_edit:picture")
    psz = sz("photo_edit:picture")
    dw = min(psz[0], psz[1] * 4 / 3) * 0.95
    dh = dw * 3 / 4
    spots = {"sky": (pic[0], pic[1] - dh * 0.3), "skin": (pic[0] - dw / 3, pic[1] + dh * 0.3),
             "grey": (pic[0], pic[1] + dh * 0.3), "red": (pic[0] + dw / 3, pic[1] + dh * 0.3)}

    def colours():
        S.pg.mouse.move(1, 1); time.sleep(0.8)
        img = png_rgb(S.pg.screenshot())
        return {k: avg(img, *xy) for k, xy in spots.items()}

    S.click_xy(*spots["sky"]); time.sleep(1.2)
    band = ed().get("mixBand")
    rec("a click on the sky picks Blue and switches picking off", band == "blue" and ed().get("picking") is False, str(band))
    S.shot(f"{p}-2-picked")

    # Hue: real click right of the slider's middle.
    c0 = colours()
    h = tgt("photo_edit:mix_slider:hue")
    S.click_xy(h[0] + sz("photo_edit:mix_slider:hue")[0] * 0.3, h[1]); time.sleep(1.2)
    m = mix()
    rec("hue set on the picked band only", list(m.keys()) == [band] and (m[band].get("hue") or 0) > 0, str(m))
    c1 = colours()
    d = {k: max(abs(a - b) for a, b in zip(c0[k], c1[k])) for k in spots}
    print("pixels before", {k: [round(v) for v in c] for k, c in c0.items()}, "after", {k: [round(v) for v in c] for k, c in c1.items()})
    rec("pixels: the sky changed", d["sky"] >= 12, str(d))
    rec("pixels: skin, grey and red stayed (within 4)", max(d["skin"], d["grey"], d["red"]) <= 4, str(d))
    S.shot(f"{p}-3-hue")

    # The band's Reset, then Undo brings it back.
    S.click_text("photo_edit:mix_reset"); time.sleep(1)
    rec("band Reset clears it", not mix(), str(mix()))
    subprocess.run(["xdotool", "key", "ctrl+z"], check=False)
    time.sleep(1)
    rec("Undo brings it back", band in mix(), str(mix()))

    # SMOKE: click into the picture, type a key, wheel-scroll the panel.
    S.click_xy(pic[0], pic[1]); time.sleep(0.6)
    rec("smoke: click into picture keeps editor", bool(tgt("photo_edit:panel")))
    subprocess.run(["xdotool", "key", "l"], check=False); time.sleep(0.8)
    rec("smoke: typing L opens Light", ed().get("tab") == "light", str(ed().get("tab")))
    subprocess.run(["xdotool", "key", "o"], check=False); time.sleep(0.8)
    before = tgt("photo_edit:mix_slider:brightness")
    pan = tgt("photo_edit:panel")
    S._at(pan[0], pan[1])
    subprocess.run(["xdotool", "click", "--repeat", "4", "5"], check=True); time.sleep(0.8)
    after = tgt("photo_edit:mix_slider:brightness")
    rec("smoke: wheel over the panel is handled (no error, panel still there)", bool(after) and bool(before), f"{before} -> {after}")

    # Save, close, reopen: the mix is still there.
    kept = mix()
    def _diag(tag):
        e = ed(); print("DIAG", tag, {k: e.get(k) for k in ("id","unsaved","saving","ask","error","message","writable","whyNot","foreign","loaded")}, flush=True)
        pid = e.get("id")
        if pid is not None:  # what the server holds for this photo, read straight from the API
            r = S.pg.evaluate("""async id => { const r = await fetch(location.origin + '/api/photos/edits/' + id, {credentials: 'same-origin'});
                const t = await r.text(); let e = null; try { e = JSON.parse(t).edits } catch (x) {}
                return [r.status, t.length, JSON.stringify(e)] }""", pid)
            print("DIAG", tag, "API GET edits", pid, "status", r[0], "len", r[1], "edits", (r[2] or "")[:160], flush=True)
    _diag("before save")
    S.click_text("photo_edit:save"); time.sleep(2.5)
    rec("saved (nothing unsaved)", not ed().get("unsaved"), str(ed().get("unsaved")))
    _diag("after save")
    if tgt("photo_edit:close"):  # Save may leave the editor open
        S.click_text("photo_edit:close"); time.sleep(1.5)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    _diag("after reopen")
    rec("reopen keeps the Colour mix", bool(kept) and mix() == kept, f"{kept} -> {mix()}")
    S.shot(f"{p}-4-end")
    ok = all(res) and res
    print(("ALL PASS" if ok else "SOME FAIL"), f"{sum(res)}/{len(res)}")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
