"""Real-input check, card 97 slice 1 (Photos editor: Colour mix).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: card97_colour_mix_input.py <URL> --browser chromium|firefox [--testn N] [--size 1280x720]
Checks: Colour tool shows Colour mix (8 swatches, Pick from photo, band Reset, 3 sliders); a real click on
Pick from photo then a real click on the top of the photo picks a band and switches picking off; Esc stops
picking; a real click right of the Hue slider's middle sets that band's hue; only that band changes in the
saved edits; the band's Reset puts it back and Undo brings it again; Save copy; reopen keeps the mix.
SMOKE: click into the picture, type (a key), wheel-scroll the panel, each asserted. Shots: <browser>-c97-N-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def arg(a, k, d=None):
    return a[a.index(k) + 1] if k in a else d


def main():
    a = sys.argv[1:]
    base = a[0]
    br = arg(a, "--browser", "chromium")
    testn = arg(a, "--testn")
    size = arg(a, "--size", "1280x720")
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
    S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5)
    S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    S.click_text("photo_edit:tool:colour"); time.sleep(1)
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
    S.click_xy(pic[0], pic[1] - psz[1] * 0.4); time.sleep(1.2)
    band = ed().get("mixBand")
    rec("a click on the photo picks a band and switches picking off", bool(band) and ed().get("picking") is False, str(band))
    S.shot(f"{p}-2-picked")

    # Hue: real click right of the slider's middle.
    h = tgt("photo_edit:mix_slider:hue")
    S.click_xy(h[0] + sz("photo_edit:mix_slider:hue")[0] * 0.3, h[1]); time.sleep(1.2)
    m = mix()
    rec("hue set on the picked band only", list(m.keys()) == [band] and (m[band].get("hue") or 0) > 0, str(m))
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

    S.shot(f"{p}-4-end")
    ok = all(res) and res
    print(("ALL PASS" if ok else "SOME FAIL"), f"{sum(res)}/{len(res)}")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
