#!/usr/bin/env python3
"""Card 359 real input: Docs, deleting ALL the text a comment is on deletes the comment (and its reply);
Undo (Ctrl+Z) brings text and comment back, Redo (Ctrl+Y) deletes them again; deleting only PART of the
text leaves the comment on what is left (never moved to the text before it).
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run), chromium main path + smoke.
Hook state read: balloons [{id, rect}] (one card per comment, replies sit inside their parent's card),
text (the page text), commentsPaneOpen. Seeding uses only hook commands the test server runs
(text.insert, select.text, caret.*, review.newComment, review.reply). Missing data FAILS."""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
BROWSERS = ["chromium"]


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme="light") as s:
                tag = f"{br}-light"
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                cards = lambda: [c["id"] for c in (s.snapshot("balloons") or [])]  # noqa: E731
                text = lambda: (s.snapshot("text") or "")  # noqa: E731
                s.hook("text.insert", text="alpha beta gamma delta"); time.sleep(0.5)
                s.hook("select.text", text="beta")
                one = s.hook("review.newComment", text="about beta")["id"]
                s.hook("review.reply", id=one, text="a reply to it")
                s.hook("select.text", text="delta")
                two = s.hook("review.newComment", text="about delta")["id"]
                s.key("Escape"); time.sleep(1.0)
                def focus_page():  # a real click on empty page space under the text: the keyboard goes to the page, not a comment card
                    rs = s.snapshot("shell.pageRects") or []
                    assert rs, "no page rect in the hook state"
                    s.click_xy(rs[0][0] + rs[0][2] / 2, rs[0][1] + 500); time.sleep(0.8)
                res["two-comments-shown"] = one in cards() and two in cards()
                print(f"  [{tag}] comments {one} (with a reply) and {two}; cards {cards()}", flush=True)
                s.shot(f"{tag}-before")
                # James 16 Dec: after Comment (post) the keyboard is back on the page. NO focus_page click here:
                # post a typed comment on "gamma" with the real button, then select it and press Delete.
                s.hook("select.text", text="gamma")
                three = s.hook("review.newComment", text="")["id"]; time.sleep(1.0)
                subprocess.run(["xdotool", "type", "--delay", "60", "typed note"]); time.sleep(1.0)
                # The Comment button has no hook target: it is the far-side pill at the card's bottom edge.
                card = next((c for c in (s.snapshot("balloons") or []) if c["id"] == three), None)
                assert card, "the new comment's card is not in the hook state"
                x, y, w, h = card["rect"]
                s.click_xy(x + w - 48, y + h - 22); time.sleep(1.2)
                s.hook("select.text", text="gamma"); time.sleep(0.3)
                s.key("Delete", settle=1.2)
                res["keyboard-back-on-the-page-after-post"] = "gamma" not in text() and "alpha" in text()
                print(f"  [{tag}] after post + Delete (no page click): text={text()!r} cards={cards()}", flush=True)
                s.key("ctrl+z", settle=1.2)
                res["undo-gamma-back"] = "gamma" in text() and three in cards()
                # ALL of "beta" selected by the keyboard-free hook, then a real Delete key press.
                focus_page(); s.hook("select.text", text="beta"); time.sleep(0.3)
                s.key("Delete", settle=1.2)
                res["text-deleted"] = "beta" not in text() and "alpha" in text()
                res["whole-delete-removes-the-comment"] = one not in cards() and two in cards()
                print(f"  [{tag}] after Delete: text={text()!r} cards={cards()}", flush=True)
                s.shot(f"{tag}-deleted")
                s.key("ctrl+z", settle=1.2)
                res["undo-brings-text-back"] = "beta" in text()
                res["undo-brings-the-comment-back"] = one in cards() and two in cards()
                s.key("ctrl+y", settle=1.2)
                res["redo-deletes-again"] = "beta" not in text() and one not in cards() and two in cards()
                s.key("ctrl+z", settle=1.2)
                # PART of the text: select "et" of "beta" (comment text is then "ba"), Delete.
                focus_page(); s.hook("select.text", text="et"); time.sleep(0.3)
                s.key("Delete", settle=1.2)
                res["partial-delete-keeps-the-comment"] = one in cards() and two in cards() and "ba" in text()
                print(f"  [{tag}] after partial Delete: text={text()!r} cards={cards()}", flush=True)
                s.shot(f"{tag}-partial")
                # Smoke: click into the page, type, wheel-scroll.
                rs = s.snapshot("shell.pageRects") or []
                r = rs[0] if rs else None
                res["page-rect"] = bool(r)
                if r:
                    s.click_xy(r[0] + min(r[2] / 2, 200), r[1] + 120); time.sleep(0.6)
                    subprocess.run(["xdotool", "type", "--delay", "60", " zzz "]); time.sleep(1.5)
                    res["smoke-click-type"] = "zzz" in text()
                    y0 = (s.snapshot("shell.pageRects") or [[0, 0]])[0][1]
                    s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(1.2)
                    y1 = (s.snapshot("shell.pageRects") or [[0, 0]])[0][1]
                    print(f"  [{tag}] wheel page y {y0} -> {y1}", flush=True)
                    # A one-page document may not scroll: only a page that moved the wrong way fails.
                    res["smoke-wheel"] = y1 <= y0
        except Exception as e:
            res["error"] = False
            print(f"  [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
        fails += not ok
    return fails


def main():
    base = os.environ.get("SBK_BASE")
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    BROWSERS[:] = [pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")]
    sys.exit(1 if run(base, None) else 0)


if __name__ == "__main__":
    main()
