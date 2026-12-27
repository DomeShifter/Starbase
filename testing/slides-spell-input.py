#!/usr/bin/env python3
"""Real-input check of Slides spell check (Chromium + Firefox, light theme), real X clicks and keys:
    python3 slides-spell-input.py <chromium|firefox> <test server number> [stage]
Run on the build box inside xvfb-run next to starbase_ui.py (ship_and_run does that).

Where things are: the hook gives no rect for text inside the slide, so the script finds the slide on the
screenshot (the white page), takes the title box from the layout's fixed fractions of it, and finds the
underlined words by their red wavy underline pixels (cluster of red pixels = one word). The checks use
those spots, not guessed coordinates. Sheets' Settings choice (localStorage `starsheets.spell`,
{"on":bool,"lang":"en-GB"|"en-US"}) decides UK/US and on/off.
"""
import io, json, re, subprocess, sys, time, urllib.parse, zipfile
from PIL import Image
from starbase_ui import Session

TITLE = (0.5, 0.336)            # centre of the title placeholder as a fraction of the slide (title layout)
TEXT_Y = None
TITLE_BOX = (0.125, 0.16, 0.875, 0.51)  # x0, y0, x1, y1 fractions of the slide


def snap(s):
    return Image.open(io.BytesIO(s.pg.screenshot())).convert("RGB")


def slide_rect(s):
    """Bounding box of the pure-white page inside the canvas area."""
    im = snap(s); w, h = im.size; px = im.load()
    xs, ys = [], []
    for y in range(125, min(h, 715), 3):
        for x in range(240, w, 3):
            if px[x, y] == (255, 255, 255): xs.append(x); ys.append(y)
    return min(xs), min(ys), max(xs), max(ys)


def box(s):
    x0, y0, x1, y1 = slide_rect(s); w, h = x1 - x0, y1 - y0
    return [x0 + TITLE_BOX[0] * w, y0 + TITLE_BOX[1] * h, x0 + TITLE_BOX[2] * w, y0 + TITLE_BOX[3] * h]


def marked(s):
    """x-centres (page px) of red underline clusters inside the title box, left to right."""
    bx = box(s); im = snap(s); px = im.load(); cols = []
    for x in range(int(bx[0]), int(bx[2])):
        if any(px[x, y][0] > 170 and px[x, y][1] < 90 and px[x, y][2] < 90 for y in range(int(bx[1]), int(bx[3]))): cols.append(x)
    out, run = [], []
    for x in cols:
        if run and x - run[-1] > 12: out.append(run); run = []
        run.append(x)
    if run: out.append(run)
    ys = [y for x in cols for y in range(int(bx[1]), int(bx[3])) if px[x, y][0] > 170 and px[x, y][1] < 90 and px[x, y][2] < 90]
    global TEXT_Y; TEXT_Y = (min(ys) - 8) if ys else None   # just above the underline: the engine hit zone is 24 units over it
    return [(r[0] + r[-1]) / 2 for r in out if r[-1] - r[0] >= 8]


def text_click(s):
    x0, y0, x1, y1 = slide_rect(s); w, h = x1 - x0, y1 - y0
    return x0 + TITLE[0] * w, y0 + TITLE[1] * h


def api(s, method, path, body=None):
    r = s.ctx.request.fetch(s.base + path, method=method, data=json.dumps(body) if body is not None else None,
                            headers={"content-type": "application/json"})
    try: return r.status, r.json()
    except Exception: return r.status, None


def words(s):
    return (api(s, "GET", "/api/words")[1] or {}).get("words")


def set_pref(s, on=True, lang="en-GB"):
    s.pg.evaluate("p => localStorage.setItem('starsheets.spell', p)", json.dumps({"on": on, "lang": lang}))


def open_slides(s):
    s.open("slides")
    s.wait_for(lambda: (s.snapshot("spelling") or {}).get("dictionary") or (s.snapshot("spelling") or {}).get("on") is False, 40)
    time.sleep(3)


def type_title(s, text):
    x, y = text_click(s); s.click_xy(x, y); s.click_xy(x, y); time.sleep(1)
    subprocess.run(["xdotool", "type", "--delay", "60", text], check=True)
    s.key("Home"); time.sleep(3)   # the word under the caret is never marked: park it at the start


ROW_Y = 0.44   # the text line of a filled title, as a fraction of the slide height


def edit_title(s, park="Home"):
    """After a (re)load nothing is in edit mode: click into the title text, caret to the start."""
    x0, y0, x1, y1 = slide_rect(s); w, h = x1 - x0, y1 - y0
    s.click_xy(x0 + 0.5 * w, y0 + ROW_Y * h); s.click_xy(x0 + 0.5 * w, y0 + ROW_Y * h); time.sleep(1); s.key(park); time.sleep(3)


def menu_rows(s, before, cx):
    """Rows (y centres) of the context menu that appeared after `before`: the card is what changed on screen.
    Rows are the dark-text lines inside it. Returns (x_to_click, [y...]) top to bottom."""
    after = snap(s); a, b = before.load(), after.load(); w, h = after.size
    pts = [(x, y) for y in range(60, h, 2) for x in range(int(cx), min(w, int(cx) + 260), 2)
           if sum(abs(a[x, y][i] - b[x, y][i]) for i in range(3)) > 60]
    x0 = min(p[0] for p in pts); x1 = max(p[0] for p in pts); y0 = min(p[1] for p in pts); y1 = max(p[1] for p in pts)
    rows, run = [], []
    for y in range(y0 + 4, y1 - 2):
        dark = sum(1 for x in range(x0 + 8, x1 - 8) if sum(b[x, y]) < 330)
        if dark >= 2: run.append(y)
        elif run: rows.append((run[0] + run[-1]) / 2); run = []
    if run: rows.append((run[0] + run[-1]) / 2)
    items = []   # letters with a gap (g, p, y, ...) split a line in two: lines closer than 18 px are one item
    for r in rows:
        if items and r - items[-1][-1] < 18: items[-1].append(r)
        else: items.append([r])
    rows = [(i[0] + i[-1]) / 2 for i in items]
    return x0 + 40, rows


def pick(s, x, y, which):
    """Right-click the word at (x, y), return the menu rows and click item `which`: an int from the top,
    'ignore' (counted from the bottom: the menu ends with 10 fixed rows after it) or 'add'."""
    before = snap(s); s.right_click_xy(x, y); time.sleep(1)
    if which == "add":
        return s.click_text("word:add", settle=2)
    mx, rows = menu_rows(s, before, x)
    n = len(rows)
    idx = which if isinstance(which, int) else n - 11
    print(f"menu rows {n} ({n - 11} suggestions), clicking row {idx}", flush=True)
    s.shot(f"{s.br}-menu-{which}")
    s.click_xy(mx, rows[idx]); time.sleep(2)
    return n


def deck_id(s, secs=30):
    def f():
        m = re.search(r"[?&]file=([^&]+)", s.pg.url); return m and m.group(1)
    return s.wait_for(f, secs)


def title_text(s, did):
    """The text of slide 1 as saved on the server (the pptx's a:t runs), so spelling edits would show."""
    r = s.ctx.request.get(f"{s.base}/api/files/{did}")
    z = zipfile.ZipFile(io.BytesIO(r.body()))
    return " ".join(re.findall(r"<a:t>([^<]*)</a:t>", z.read("ppt/slides/slide1.xml").decode()))


def saved_text(s, did, want_change_from=None, secs=20):
    end = time.time() + secs
    while time.time() < end:
        t = title_text(s, did)
        if t and t != want_change_from: return t
        time.sleep(1.5)
    return title_text(s, did)


def reopen(s, did, prefs=None, park="Home"):
    s.open("slides", path=f"/slides/?file={did}&test")
    if prefs is not None: set_pref(s, **prefs); s.open("slides", path=f"/slides/?file={did}&test")
    s.wait_for(lambda: (s.snapshot("spelling") or {}).get("dictionary") or (s.snapshot("spelling") or {}).get("on") is False, 40)
    time.sleep(3); edit_title(s, park)


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    br, testn = a[0], int(a[1])
    res = {}
    with Session(br, testn=testn, theme="light") as s:
        s.sign_in("ada")
        for w in words(s) or []: api(s, "DELETE", "/api/words/" + urllib.parse.quote(w, safe=""))
        open_slides(s)
        st = s.snapshot("spelling") or {}
        res["default_uk_on_dictionary"] = bool(st.get("dictionary")) and st.get("lang") == "en-GB" and st.get("on")
        type_title(s, "colour wrld teh")
        m = marked(s); print("underlines at", m, "text row y", TEXT_Y, flush=True)
        res["two_marked_not_colour"] = len(m) == 2 and m[0] > 740   # colour ends near x=725
        s.shot(f"{br}-1-underline")
        did = deck_id(s); res["saved_on_server"] = bool(did)
        t0 = saved_text(s, did); print("saved text:", t0, flush=True)
        ty = TEXT_Y
        # suggestion 'the' replaces teh
        pick(s, m[1], ty, 0); s.key("Home"); time.sleep(2)
        s.shot(f"{br}-3-after-pick")
        t1 = saved_text(s, did, t0); print("after pick:", t1, flush=True)
        res["pick_the_replaced_teh"] = bool(re.search(r"\bthe\b", t1)) and "teh" not in t1 and "wrld" in t1
        res["pick_leaves_wrld_marked"] = len(marked(s)) == 1
        # Ignore All on wrld: unmarked for this session
        m = marked(s); pick(s, m[0], TEXT_Y, "ignore"); s.key("Home"); time.sleep(2)
        res["ignore_all_unmarks"] = len(marked(s)) == 0
        s.shot(f"{br}-4-ignored")
        # reload: the ignore was only for the session, wrld is marked again; text unchanged
        reopen(s, did)
        res["ignore_is_session_only"] = len(marked(s)) == 1
        res["text_same_after_reload"] = title_text(s, did) == t1
        # Add to Dictionary wrld
        m = marked(s); pick(s, m[0], TEXT_Y, "add"); s.key("Home"); time.sleep(3)
        res["add_unmarks_now"] = len(marked(s)) == 0
        time.sleep(2); w = words(s); res["add_in_api"] = w == ["wrld"]; print("words:", w, flush=True)
        reopen(s, did)
        res["add_unmarked_after_reload"] = len(marked(s)) == 0
        s.shot(f"{br}-5-added-reloaded")
        # a words-API word (as Sheets/Docs add it) is not marked in Slides after a reload: new deck with a word added by API
        api(s, "POST", "/api/words", {"word": "flibber"})
        s.open("slides"); open_slides(s); type_title(s, "colour flibber teh")
        m2 = marked(s); print("api word deck underlines", m2, flush=True)
        res["api_word_not_marked"] = len(m2) == 1 and m2[0] > 850   # only teh (the last word), not flibber
        s.shot(f"{br}-6-api-word")
        did2 = deck_id(s)
        # settings: US marks colour, Off marks nothing
        reopen(s, did, {"on": True, "lang": "en-US"}, park="End")   # caret at the end: the word under it is never marked
        m = marked(s); print("US underlines", m, flush=True)
        res["us_marks_colour"] = len(m) == 1 and m[0] < 700
        s.shot(f"{br}-7-us")
        reopen(s, did, {"on": False, "lang": "en-GB"})
        res["off_no_underlines"] = len(marked(s)) == 0
        reopen(s, did, {"on": True, "lang": "en-GB"})
        res["text_same_at_end"] = title_text(s, did) == t1
        for w in words(s) or []: api(s, "DELETE", "/api/words/" + urllib.parse.quote(w, safe=""))
    # a second account still sees wrld marked
    with Session(br, testn=testn, theme="light") as b:
        b.sign_in("bob"); open_slides(b)
        res["bob_has_no_words"] = (words(b) or []) == []
        type_title(b, "colour wrld teh")
        res["bob_sees_wrld_marked"] = len(marked(b)) == 2
        b.shot(f"{br}-8-bob")
    print("RESULT", json.dumps(res))
    bad = [k for k, v in res.items() if not v]
    print("FAILED:", bad if bad else "none")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
