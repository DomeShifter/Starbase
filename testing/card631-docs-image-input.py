#!/usr/bin/env python3
"""Card 631, real mouse and keys: Docs > Format > Image > Image options. The image is read from the saved file.
 1. From the menu: nothing to save at first and the width has the keyboard; a width with Enter changes both sides; all
    parts at once, an accent in the description, one Undo; there after a reload; Escape changes nothing.
 2. From the right-click and the toolbar. An open list takes the first Escape. Tab goes through the fields.
 3. After Save and after Escape the page has the keyboard: Delete takes the image out, one Undo brings it back.
 4. Crop and Reset image: nothing is squeezed.
 5. Suggesting says that it is no suggestion. A low window keeps its buttons. Somebody who views has no way in.
Pictures for a look at them (SHOTS, STARBASE_THEME=light|dark), 1200 px wide.
    card631-docs-image-input.py --testn 38 [--browsers chromium]
"""
import io, os, re, subprocess, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
PNG = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAQ0lEQVR4nO3PQQ0AIBDAMMC/5+ECkHQV0LszVgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAADwN1kQAAEVb1GxAAAAAElFTkSuQmCC"
EMU = 360000  # a centimetre


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])
    time.sleep(1)


def images_of(body):
    """Each image's size in cm, turn, flips, description and wrapping, as the file says them."""
    x = zipfile.ZipFile(io.BytesIO(body)).read("word/document.xml").decode()
    out = []
    for kind, m in re.findall(r"<wp:(inline|anchor)\b(.*?)</wp:\1>", x, re.S):
        size = re.search(r'<wp:extent cx="(\d+)" cy="(\d+)"', m)
        frame = re.search(r"<a:xfrm\b([^>]*)>", m)
        at = dict(re.findall(r'(\w+)="([^"]*)"', frame[1] if frame else ""))
        wrap = re.search(r"<wp:wrap(\w+)", m)
        said = re.search(r'<wp:docPr\b[^>]*\bdescr="([^"]*)"', m)
        crop = re.search(r"<a:srcRect\b([^>]*)", m)
        out.append({"cm": [round(int(v) / EMU, 1) for v in size.groups()], "turn": int(at.get("rot", 0)) // 60000, "flip": at.get("flipH", "0") in ("1", "true"),
                    "alt": said[1] if said else "", "wrap": wrap[1] if kind == "anchor" and wrap else kind, "crop": bool(crop and re.search(r'"[1-9]', crop[1]))})
    return out


def run(base, testn):
    fails = 0
    theme = os.environ.get("STARBASE_THEME") or "light"
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                win = lambda: s.snapshot("shell.dialogs.image")
                shut = lambda: s.wait_for(lambda: win() is None, 10)
                shot = lambda name: s.shot(f"{br}-{theme}-{name}")
                caret = lambda: s.snapshot("caret")
                api = s.base + "/api/files"

                def press(name):
                    s.wait_for(lambda: f"image:{name}" in (s.snapshot("targets") or {}), 10)
                    x, y = s._locate(f"image:{name}"); s.click_xy(x, y); time.sleep(0.4)

                def write(field, text):
                    press(field); s.key("ctrl+a"); typ(text)

                def menu(row):
                    s.click_text("menu:Format"); time.sleep(0.5); s.click_text("Image"); time.sleep(0.8)
                    if row: s.click_text(row)

                def opened(how):
                    if not s.wait_for(win, 10): raise AssertionError(f"{how}: the window did not open")
                    time.sleep(0.5)

                def show():
                    menu("Image options"); opened("menu")

                def fid():
                    return re.search(r"file=([^&]+)", s.pg.url)[1]

                def saved(want, secs=30):
                    """Whether the images of the saved file come to be these; each of `want` names what is looked at."""
                    got = []
                    def there():
                        got[:] = images_of(s.pg.request.get(f"{api}/{fid()}").body())
                        return len(got) == len(want) and all(g.get(k) == v for g, w in zip(got, want) for k, v in w.items())
                    ok = bool(s.wait_for(there, secs))
                    if not ok: print(f"  the file says {got}, not {want}", flush=True)
                    return ok

                def reload():
                    url = s.pg.url; s.pg.goto("about:blank"); s.open("docs", path="/" + url.split("/", 3)[3]); time.sleep(3)

                def choose():
                    """Chooses the image, which stands alone in the second paragraph."""
                    s.hook("select.range", anchor={"block": 1, "off": 0}, focus={"block": 1, "off": 1}); time.sleep(0.8)

                s.sign_in("ada"); s.pg.set_viewport_size({"width": 1200, "height": 800})
                s.open("docs"); time.sleep(3)
                s.click_xy(600, 420); typ("The garden survey"); s.key("Return")
                s.hook("insert.picture", data=PNG, width=100); time.sleep(2)
                # A real click on it: between the caret before and after it.
                after = caret(); s.key("Left"); time.sleep(0.6); before = caret()
                mid = ((before["x"] + after["x"]) / 2, after["y"] + after["h"] - 20)
                s.click_xy(*mid); time.sleep(1)
                # 1
                menu(None); shot("i0-menu"); s.click_text("Image options"); opened("menu"); shot("i1-open")
                w = win(); res["nothing to save"] = w["save"] is False and w["width"] == w["height"] == "3.53 cm" and w["wrap"] == "Inline"
                typ("5"); res["both sides"] = win()["height"] == "5 cm"; shot("i2-width")
                s.key("Return"); res["enter saves"] = bool(shut()); res["in the file"] = saved([{"cm": [5.0, 5.0], "wrap": "inline"}])
                show(); press("wrap"); shot("i3-list"); press("wrap:Square"); write("alt", "Two cafés by the river")
                write("width", "4"); press("more"); write("rotation", "30"); shot("i4-more"); press("flipH"); press("save")
                res["save closes"] = bool(shut()); time.sleep(1); shot("i5-result")
                mine = {"cm": [4.0, 4.0], "wrap": "Square", "turn": 330, "flip": True, "alt": "Two cafés by the river"}
                res["all parts"] = saved([mine])
                s.key("ctrl+z"); res["one undo"] = saved([{"cm": [5.0, 5.0], "wrap": "inline", "turn": 0, "alt": ""}])
                s.key("ctrl+y"); res["and redo"] = saved([mine])
                reload(); choose(); show(); w = win()
                res["there after a reload"] = (w["wrap"], w["alt"], w["rotation"], w["flipH"], w["more"], w["save"]) == ("Square", mine["alt"], "330°", True, True, False)
                write("width", "9"); s.key("Escape"); res["escape closes"] = bool(shut()); time.sleep(3)
                res["and changes nothing"] = saved([mine], 5)
                # 2
                show(); press("wrap"); press("wrap:Inline"); write("rotation", "0"); press("flipH"); press("save"); shut()
                res["back in line"] = saved([{"wrap": "inline", "turn": 0, "flip": False}])
                s.key("ctrl+End"); time.sleep(0.5); after = caret(); s.key("Left"); time.sleep(0.6); before = caret()
                mid = ((before["x"] + after["x"]) / 2, after["y"] + after["h"] - 20)
                s.click_xy(*mid); time.sleep(0.6); s.click_xy(*mid, button=3); time.sleep(1); shot("i6-right-click")
                s.click_text("Image options"); opened("right-click")
                press("wrap"); s.key("Escape"); time.sleep(0.5); res["the list takes an escape"] = win() is not None
                s.key("Escape"); res["the window the next"] = bool(shut())
                if "Image options" in (s.snapshot("targets") or {}):
                    s.click_text("Image options"); opened("toolbar")
                else:
                    print("  (the toolbar has no room for the image's buttons: from the menu)", flush=True); show()
                s.key("Tab"); s.key("ctrl+a"); typ("3"); res["tab goes to the height"] = win()["height"] == "3" and win()["width"] == "3 cm"
                # 3
                s.key("Return"); res["enter from there"] = bool(shut()) and saved([{"cm": [3.0, 3.0]}])
                show(); s.key("Escape"); shut(); time.sleep(0.5); s.key("Delete"); res["the page has the keys"] = saved([])
                s.key("ctrl+z"); res["undo brings it back"] = saved([{"cm": [3.0, 3.0]}])
                # 4
                choose(); s.hook("picture.crop", left=0.5, width=42.52, height=85.04); res["cropped"] = saved([{"cm": [1.5, 3.0], "crop": True}])
                menu("Reset image"); res["reset squeezes nothing"] = saved([{"cm": [3.0, 3.0], "crop": False}])
                # 5
                s.hook("review.trackChanges", value=True); time.sleep(0.5); choose(); show(); shot("i7-suggesting")
                res["says it is no suggestion"] = "not a suggestion" in (win()["note"] or ""); press("cancel"); shut()
                s.hook("review.trackChanges", value=False); time.sleep(0.5)
                s.pg.set_viewport_size({"width": 1200, "height": 600}); time.sleep(2); choose(); show(); shot("i8-low")
                y = lambda n: s.snapshot("targets")[f"image:{n}"][1]
                res["low window"] = y("save") < 590 and y("cancel") < 590 and y("close") > 10
                write("width", "6"); s.key("Return"); res["and saves"] = bool(shut()) and saved([{"cm": [6.0, 6.0]}])
                s.pg.set_viewport_size({"width": 1200, "height": 800}); time.sleep(2)
                s.hook("view.viewing", value=True); time.sleep(0.8); menu("Image options"); time.sleep(1)
                res["grey for a viewer"] = win() is None
                s.key("Escape"); s.key("Escape")
        except Exception as e:
            res["no error"] = False; print(f"  [{br} {theme}] {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br} {theme}] {res}", flush=True)
        fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/s631"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsimage631", pyname="docs_image_input.py", shots_to=out,
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(base, testn) else 0)
