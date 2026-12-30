#!/usr/bin/env python3
"""Card 487 real input: keys pressed while working on the slide never take the slide; in the list of slides they work on slides.
A deck of four slides, a real mouse and real keys.
  card : the card's own steps: a shape picked, then Delete, Backspace or Ctrl+X twice, and Delete held down. WANTED: the shape goes, every slide stays.
  heldslide : a shape picked, Ctrl+X held down. WANTED: the shape goes, every slide stays.
  heldlist : a slide clicked in the list, Ctrl+X held down. WANTED: one slide goes; pressed anew, one more.
  burst : a shape copied, a slide clicked in the list, then Ctrl+V, Backspace, Delete while the page is busy, so that they arrive together.
    WANTED: the pasted shape goes, the slide stays; the same as with the keys apart.
  arrows : a slide clicked in the list, Delete, an arrow, Delete. WANTED: two slides go.
  several : two slides picked in the list, Delete. WANTED: both go, one Undo brings both back.
  backspace : one slide, then two, picked in the list, Backspace. WANTED: they go, as with Delete.
  duplicate : one slide, then two, picked in the list, Ctrl+D. WANTED: each gets a copy.
  shiftarrow : a slide clicked in the list, Shift+Down, Delete. WANTED: two slides go. The same with Shift+Up.
  aftershow : a slide clicked in the list, a show, Escape, then Delete, Backspace and Ctrl+X. WANTED: every slide stays.
  menu : a slide right-clicked in the list, then Delete, Backspace, Ctrl+D and Ctrl+X while its menu is open. WANTED: every slide stays; after Escape, Delete takes one.
  folded : Grid view, slides 2 and 3 picked, slide 3 in a section that is folded shut, Delete. WANTED: every slide stays and the section opens; Delete again takes both.
  back : two slides picked in the list, a click on the slide, then Delete, Backspace, Ctrl+X. WANTED: every slide stays.
  after : on the slide after Undo, after Page Down, after typing words and after a show: Delete twice and Ctrl+X. WANTED: every slide stays.
heldslide and heldlist count the browser's own cut events: fewer than two means the key was not repeated, and the run is INVALID.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import os, secrets, subprocess, sys, time, traceback

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, SetupError  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
THUMB2 = (130, 315)  # slide 2 in the list
BETA = (20, 377)  # the arrow of the second section in Grid view


class Deck:
    def __init__(self, s, case):
        self.s, self.res = s, {}
        stem = f"c487-{case}-{secrets.token_hex(3)}"
        r = s.ctx.request.post(f"{s.base}/api/new?kind=slides&name={stem}&folder=&token={stem}")
        s.need(r.ok, "presentation made", r.status)
        s.open("slides", path=f"/slides/?file={r.json()['id']}&test")
        s.need(s.wait_for(lambda: s.snapshot("shell.serverName") and s.snapshot("shapeDump") is not None, 40), "opened")
        s.pg.wait_for_timeout(2000)
        for i in (1, 2, 3):
            s.hook("slide.new", at=i, layout="blank")
            s.hook("slide.go", index=i)
            s.hook("insert.textBox", rect=[60, 420, 300, 40], text=f"SLIDE{i + 1}")
        s.hook("slide.go", index=1)
        s.need(self.slides() == 4 and "SLIDE2" in self.shapes(), "four slides, the second is shown")
        s.pg.evaluate("() => { window.cuts487 = 0; document.addEventListener('cut', () => window.cuts487++, true); }")

    def slides(self):
        return self.s.snapshot("slides")

    def shapes(self):
        return self.s.snapshot("shapeDump") or ""

    def star(self):
        """A star on the slide, picked."""
        self.s.hook("shape.insert", preset="star5", rect=[300, 150, 200, 200])
        self.s.need(self.s.wait_for(lambda: "star5" in self.shapes(), 10, 0.2), "the star is on the slide")

    def in_list(self):
        self.s.click_xy(*THUMB2)
        self.s.need(self.s.snapshot("current") == 1, "slide 2 is clicked in the list")

    def pick_two(self):
        """Slides 2 and 3, picked with the mouse: down from 2 to 3 with the arrow, then Ctrl+click on 2."""
        self.in_list()
        self.s.key("Down")
        self.s.need(self.s.snapshot("current") == 2, "the arrow goes to slide 3")
        self.s.click_xy(*THUMB2, ctrl=True)

    def on_slide(self):
        """A click beside the words on the slide."""
        w, h = self.s.pg.evaluate("[innerWidth, innerHeight]")
        self.s.click_xy(w * 0.55, h * 0.45)

    def hold_cut(self):
        """Holds Ctrl+X for a second and a half; how many cut events the browser sent."""
        s = self.s
        before = s.pg.evaluate("window.cuts487")
        subprocess.run(["xdotool", "keydown", "ctrl", "keydown", "x"], check=True)
        try:
            s.pg.wait_for_timeout(1500)
        finally:
            subprocess.run(["xdotool", "keyup", "x", "keyup", "ctrl"], check=True)
        s.pg.wait_for_timeout(700)
        sent = s.pg.evaluate("window.cuts487") - before
        print(f"  cut events while held: {sent}", flush=True)
        if sent < 2:
            raise SetupError(f"the held key was not repeated ({sent} cut events)")


def heldslide(d):
    d.star()
    d.hold_cut()
    d.res["the shape goes"] = "star5" not in d.shapes()
    d.res["every slide stays"] = d.slides() == 4


def heldlist(d):
    d.in_list()
    d.hold_cut()
    d.res["one slide goes"] = d.slides() == 3
    left = d.slides()
    d.s.key("ctrl+x")
    d.res["pressed anew, one more"] = d.slides() == left - 1


def card(d):
    s = d.s
    for key in ("Delete", "BackSpace", "ctrl+x"):
        d.star()
        s.key(key)
        s.key(key)
        d.res[f"{key} twice: the shape goes"] = "star5" not in d.shapes()
        d.res[f"{key} twice: every slide stays"] = d.slides() == 4
    d.star()
    subprocess.run(["xdotool", "keydown", "Delete"], check=True)
    s.pg.wait_for_timeout(1500)
    subprocess.run(["xdotool", "keyup", "Delete"], check=True)
    s.pg.wait_for_timeout(700)
    d.res["Delete held: the shape goes"] = "star5" not in d.shapes()
    d.res["Delete held: every slide stays"] = d.slides() == 4


def burst(d):
    s = d.s
    d.star()
    s.key("ctrl+x")
    s.need("star5" not in d.shapes(), "the star is cut")
    d.in_list()
    s.key("ctrl+v")
    s.need("star5" in d.shapes(), "from the list, the star is pasted on the slide")
    for key in ("BackSpace", "Delete"):
        s.key(key)
    d.res["apart: the slide stays"] = d.slides() == 4
    d.res["apart: the shape goes"] = "star5" not in d.shapes()
    if d.slides() < 4:
        return
    d.in_list()
    s.pg.evaluate("""() => { window.frames487 = []; let n = 0; const tick = () => { if (++n < 600) requestAnimationFrame(tick); };
        requestAnimationFrame(tick);
        for (const what of ['paste', 'keydown']) document.addEventListener(what, (e) => {
            if (what === 'paste' || ['Backspace', 'Delete'].includes(e.key)) window.frames487.push(n); }, true);
        setTimeout(() => { const end = performance.now() + 1500; while (performance.now() < end); }, 300); }""")
    time.sleep(0.7)
    subprocess.run(["xdotool", "key", "--delay", "20", "ctrl+v", "BackSpace", "Delete"], check=True)
    s.pg.wait_for_timeout(2500)
    at = s.pg.evaluate("window.frames487")
    print(f"  drawn frame of the paste and each key: {at}; status: {s.snapshot('status')}", flush=True)
    if len(at) != 3 or len(set(at)) != 1:
        raise SetupError(f"the keys did not arrive in one frame ({at})")
    d.res["together: the slide stays"] = d.slides() == 4
    d.res["together: the shape goes"] = "star5" not in d.shapes()


def arrows(d):
    d.in_list()
    d.s.key("Delete")
    d.res["Delete takes the slide"] = d.slides() == 3
    at = d.s.snapshot("current")
    d.s.key("Up")
    d.res["an arrow goes to the next slide"] = d.s.snapshot("current") == at - 1
    d.s.key("Delete")
    d.res["and Delete takes that one"] = d.slides() == 2


def backspace(d):
    d.in_list()
    d.s.key("BackSpace")
    d.res["one goes"] = d.slides() == 3
    if d.slides() < 4:
        d.s.key("ctrl+z")
    d.s.need(d.slides() == 4, "four slides again")
    d.pick_two()
    d.s.key("BackSpace")
    d.res["two go"] = d.slides() == 2


def duplicate(d):
    d.in_list()
    d.s.key("ctrl+d")
    d.res["one gets a copy"] = d.slides() == 5
    n = d.slides()
    d.pick_two()
    d.s.key("ctrl+d")
    d.res["two get copies"] = d.slides() == n + 2
    print(f"  status: {d.s.snapshot('status')}", flush=True)


def shiftarrow(d):
    for key in ("shift+Down", "shift+Up"):
        d.in_list()
        d.s.key(key)
        d.s.key("Delete")
        left = d.slides()
        print(f"  {key}, Delete: {left} slides left", flush=True)
        d.res[f"{key}: two go"] = left == 2
        d.s.key("ctrl+z")
        d.s.need(d.slides() == 4, "Undo brought them back")


def show(d):
    s = d.s
    s.hook("show.start", **{"from": 1})
    s.need(s.wait_for(lambda: s.snapshot("showing"), 10, 0.2), "the show runs")
    s.key("Escape")
    s.need(s.wait_for(lambda: not s.snapshot("showing"), 10, 0.2), "the show is over")


def aftershow(d):
    d.in_list()
    show(d)
    for key in ("Delete", "BackSpace", "ctrl+x"):
        n = d.slides()
        d.s.key(key)
        d.res[f"{key}: every slide stays"] = d.slides() == n


def several(d):
    d.pick_two()
    d.s.key("Delete")
    d.res["both go"] = d.slides() == 2
    d.s.key("ctrl+z")
    d.res["one Undo brings both back"] = d.slides() == 4


def back(d):
    d.pick_two()
    d.on_slide()
    for key in ("Delete", "BackSpace", "ctrl+x"):
        d.s.key(key)
        d.res[f"{key}: every slide stays"] = d.slides() == 4


def menu(d):
    s = d.s
    d.in_list()

    def beside():
        """The picture beside the list, where the menu comes: the menu is open while it looks other than without one."""
        return s.pg.screenshot(clip={"x": 240, "y": 340, "width": 40, "height": 60})

    without = beside()
    s.right_click_xy(*THUMB2)
    s.need(s.wait_for(lambda: beside() != without, 5, 0.3), "the slide's menu is open")
    s.shot("menu")
    for key in ("Delete", "BackSpace", "ctrl+d", "ctrl+x"):
        s.need(beside() != without, f"the menu is still open before {key}")
        n = d.slides()
        s.key(key)
        d.res[f"{key}: every slide stays"] = d.slides() == n
    s.key("Escape")
    s.need(s.wait_for(lambda: beside() == without, 5, 0.3), "Escape closes the menu")
    n = d.slides()
    s.key("Delete")
    d.res["without the menu Delete takes one"] = d.slides() == n - 1


def folded(d):
    s = d.s
    s.hook("section.add", at=2, name="Beta")
    s.hook("view.sorter")
    s.hook("slide.go", index=1)
    s.pg.wait_for_timeout(1000)

    def last():
        """The picture where slide 4 stands while its section is open."""
        return s.pg.screenshot(clip={"x": 310, "y": 420, "width": 150, "height": 60})

    opened = last()
    s.click_xy(*BETA)
    s.need(s.wait_for(lambda: last() != opened, 5, 0.3), "the section is folded shut")
    s.shot("grid-folded")
    s.hook("slide.go", index=1)
    s.key("shift+Down")
    s.key("Delete")
    s.shot("grid-opened")
    d.res["the first time every slide stays"] = d.slides() == 4
    d.res["and the section opens"] = last() == opened
    if d.slides() == 4:
        s.key("Delete")
        d.res["again, both go"] = d.slides() == 2


def after(d):
    s = d.s

    def keys(what):
        n = d.slides()
        for key in ("Delete", "Delete", "ctrl+x"):
            s.key(key)
        d.res[f"after {what}: every slide stays"] = d.slides() == n == 4

    # In the list first: each of these begins with a click on the slide, which leaves it.
    d.in_list()
    d.on_slide()
    d.star()
    s.key("Delete")
    s.key("ctrl+z")
    s.need("star5" in d.shapes(), "Undo brought the star back")
    keys("Undo")
    at = s.snapshot("current")
    s.key("Next")
    s.need(s.snapshot("current") == at + 1, "Page Down goes to the next slide")
    keys("Page Down")
    s.hook("insert.textBox", rect=[60, 60, 300, 40], text="WORDS")
    s.hook("text.edit")
    s.need(s.wait_for(lambda: s.snapshot("editing"), 5, 0.2), "words are being typed")
    subprocess.run(["xdotool", "type", "--delay", "40", "more"], check=True)
    s.key("Escape")
    s.key("Escape")
    keys("typing words")
    d.on_slide()
    show(d)
    keys("a show")


CASES = {f.__name__: f for f in (card, heldslide, heldlist, burst, arrows, several, backspace, duplicate, shiftarrow, aftershow, menu, folded, back, after)}


def main():
    pos = sys.argv[1:]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails, blind = 0, 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.sign_in("ada")
                    d = Deck(s, case)
                res = d.res
                CASES[case](d)
        except SetupError as e:
            print(f"INVALID [{br}] {case}: {str(e)[:300]}", flush=True)
            blind += 1
            continue
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
    sys.exit(1 if fails else 3 if blind else 0)


if __name__ == "__main__":
    main()
