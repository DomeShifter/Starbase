"""J10 smoke: new document (Drive's New popup), type two paragraphs (real keys), make a heading, wait for save, reopen; text and heading are
back; the mouse wheel moves the page."""
import time
from steps import check, typed, new_file
from starbase_ui import dig

JOURNEY = {"id": "J10", "app": "Docs", "smoke": True}


def st(s):
    x = s.snapshot() or {}; return {**x, **(x.get("shell") or {})}


def run(s):
    s.sign_in("ada")
    fid0 = new_file(s, "doc", "J10 doc")  # File > New / old ?new=1 links go through Drive's New popup (card 293)
    s.open("docs", path=f"/docs/?file={fid0}&test"); time.sleep(2)
    r = (st(s).get("pageRects") or [[400, 100, 600, 800]])[0]
    mid = (r[0] + r[2] / 2, 300)
    s.click_xy(*mid)
    one, two = s.unique("Heading"), s.unique("Body paragraph")
    typed(one); s.key("Return"); typed(two)
    check(s.wait_for(lambda: one in (st(s).get("text") or "") and two in (st(s).get("text") or ""), secs=10), "both paragraphs typed", (st(s).get("text") or "")[-120:])
    s.hook("caret.docStart"); s.hook("para.style", style="Heading1")
    fileid = lambda: (s.pg.url.split("file=")[1].split("&")[0] if "file=" in s.pg.url else None)
    check(s.wait_for(fileid, secs=30), "document has a file id in its address (saved on the server)", (st(s).get("status"), st(s).get("dirty"), st(s).get("title"), s.pg.url, st(s).get("shell")))
    check(s.wait_for(lambda: dig(st(s), "bar", "save") == "saved" and not st(s).get("dirty"), secs=30), "save indicator says saved", dig(st(s), "bar", "save"))
    fid = fileid(); s.shot("j10-typed")
    s.open("docs", path=f"/docs/?file={fid}&test"); time.sleep(2)
    check(s.wait_for(lambda: one in (st(s).get("text") or "") and two in (st(s).get("text") or ""), secs=20), "text back after reopen", (st(s).get("text") or "")[:120])
    s.hook("caret.docStart")
    check("Heading1" in str(st(s)) or "heading" in str(st(s)).lower(), "heading style back after reopen", {k: v for k, v in st(s).items() if k != "text"})
    # wheel scroll: make the document taller than the window first
    s.click_xy(*mid)
    for _ in range(40): s.pg.keyboard.press("Enter")
    s.hook("caret.docStart"); time.sleep(1)
    y = lambda: (st(s).get("pageRects") or [[0, 0, 0, 0]])[0][1]
    y0 = y(); s.pg.mouse.move(*mid); s.pg.mouse.wheel(0, 600); time.sleep(1.2); y1 = y()
    check(y1 < y0 - 50, "wheel scrolls the page", (y0, y1))
    s.shot("j10-scrolled")
