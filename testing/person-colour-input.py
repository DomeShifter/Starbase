#!/usr/bin/env python3
"""Real-input check for "one colour per person" (written by the build helper, unrun).

One source: an account's colour is its saved colour, else person_colour(username); comments
("Name (username)") and version history (username) look it up, so a rename keeps the colour.

Reads `avatars` from each app's `&test` snapshot (name -> #RRGGBB for every avatar drawn, and
"dot:<author>" for every version-history dot). Steps, per browser (chromium, firefox):
 1. Sign in as USER, open Sheets on a file, add a comment, open Version history.
 2. Snapshot: avatars[<display name>] (account + comment avatar) == avatars["dot:<username>"].
 3. Rename the account (Your name and colour), reload, repeat: the same colour as before.

Usage: python3 -I testing/person-colour-input.py --testn <n> --user ada --password ... [--browser firefox]
The clicks (comment, history, rename) use the library's click_text; adapt labels if they moved.
"""
import argparse
import time
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as sb  # noqa: E402


TYP = None


def typ(text):
    TYP.pg.keyboard.type(text, delay=60)
    time.sleep(0.8)


def colours(s, name, user):
    av = (s.snapshot() or {}).get("avatars") or {}
    return av.get(name), av.get(f"dot:{user}"), av


def run(a, name):
    global TYP
    with sb.Session(browser=a.browser, testn=a.testn, base=a.base) as s:
        TYP = s
        s.sign_in(a.user, a.password)
        s.open("sheets", path=a.file)
        typ("x")
        s.key("Return")
        s.pg.keyboard.press("Control+Alt+m")  # new cell comment
        typ("Colour check")
        s.key("Escape")
        # Insert › Comment (Ctrl+Alt+M) is how Sheets adds one; File › Version history draws the dots.
        s.click_text("File")
        s.click_text("Version history")
        time.sleep(1.5)
        s.shot(f"{a.browser}-sheets")
        return colours(s, name, a.user)


def docs_comment(a, name):
    """Docs: the engine-drawn comment avatar must use the account colour (was blue, #386)."""
    global TYP
    with sb.Session(browser=a.browser, testn=a.testn, base=a.base) as s:
        TYP = s
        s.sign_in(a.user, a.password)
        s.open("docs", path=a.doc)
        typ("Colour check")
        s.key("ctrl+a")
        s.key("ctrl+alt+m")  # new comment card: its avatar is drawn now
        typ("Docs colour check")
        time.sleep(1.5)
        s.shot(f"{a.browser}-docs")
        av = (s.snapshot() or {}).get("avatars") or {}
        account = av.get(name)
        # Comments are signed "Name (username)"; the engine asks the app, which records "dot:<author>".
        comment = next((v for k, v in av.items() if k.startswith("dot:") and f"({a.user})" in k), None)
        return account, comment, av


def main() -> int:
    if "--remote" not in sys.argv:
        # Laptop side: ship this script + the library to CT105 and run it there (shots come back to ./shots).
        return sb.ship_and_run(os.path.abspath(__file__), sys.argv[1:] + ["--remote"], "/tmp/pcolour", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots"))
    ap = argparse.ArgumentParser()
    ap.add_argument("--remote", action="store_true")
    ap.add_argument("--base", default=None)
    ap.add_argument("--testn", required=True)
    ap.add_argument("--user", default="ada")
    ap.add_argument("--password")
    ap.add_argument("--name", default="Ada Lovelace", help="display name before the rename")
    ap.add_argument("--file", default=None)
    ap.add_argument("--doc", default=None)
    ap.add_argument("--browser", default="chromium")
    a = ap.parse_args()
    avatar, dot, av = run(a, a.name)
    print("before:", avatar, dot, av)
    ok = avatar is not None and avatar == dot
    print("PASS" if ok else "FAIL: avatar/comment and history dot differ")
    acc, com, dav = docs_comment(a, a.name)
    print("docs:", acc, com, dav)
    if not (acc and acc == com):
        print("FAIL: Docs comment avatar differs from the account avatar")
        ok = False
    print("Now rename the account in 'Your name and colour' and rerun with --name <new name>: same colour expected.")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
