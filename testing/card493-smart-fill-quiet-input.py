#!/usr/bin/env python3
"""Card 493: how often the Smart Fill card comes by itself while a person fills a table with real keys.
  table    an invented list of nine games; the person types a heading and nine rows in three columns beside it (goals in
           their own words, "Yes" nine times, short notes): no card in any of them
  names    first names typed by hand beside full names: the card on the first two cells with a real pattern, then quiet
  key      in that quiet column Ctrl+Alt+Y still shows the card, and pressed again fills the rest
  closed   the x on the first card: no other card in that column
  accept   Accept on the first card fills the column
Then the smoke part: click, type, wheel. It prints the cards counted per column.
Run: SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card493-smart-fill-quiet-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import _login, _store_js, session
from starbase_ui import click_target

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
FAILS = []
GAMES = ["Game", "Star Alpha", "Moon Miner", "Paper Harbour", "Tiny Orchard", "Iron Lantern", "Cloud Ferry", "Desert Post", "River Clock", "Night Bakery"]
TABLE = {
    "B": ["Goal", "requires mining", "dig for ore", "build a port", "grow fruit", "light the cave", "carry people", "bring letters", "mend the mill", "sell bread"],
    "C": ["Owned"] + ["Yes"] * 9,
    "D": ["Note", "play again", "too short", "with friends", "lovely music", "hard at first", "slow start", "ask Bob", "wait for sale", "finished"],
}
FULL = ["Player", "Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra", "Mary Shelley", "Tim Berners", "Linus Pauling", "Rosa Parks", "Carl Sagan"]
FIRST = ["First name"] + [n.split()[0] for n in FULL[1:]]


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, "" if ok else str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)


def invalid(why):
    print("INVALID:", why, flush=True)
    sys.exit(3)


def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            if v := fn():
                return v
        except Exception:  # the page is still loading
            pass
        time.sleep(0.1)
    return None


def state(p):
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(p, name, **params):
    return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))


def main():
    browser = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=browser, verify_theme=False) as s:
        c = s.browser.new_context(color_scheme="dark", viewport={"width": 1200, "height": 800})
        c.add_init_script(_store_js(True))
        _login(c, s.base, "ada", "adapassword")

        def fresh(left):
            """A new spreadsheet with `left` in column A."""
            for p in list(c.pages):
                p.close()
            name = quote(s.unique("c493") + secrets.token_hex(2))
            fid = c.request.post(s.base + f"/api/new?kind=sheet&name={name}&folder=&token=r{secrets.token_hex(5)}").json()["id"]
            p = c.new_page()
            s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and state(p).get("live"), 60):
                invalid(f"the file is not open and live: {str(state(p))[:300]}")
            if state(p).get("smartFillOff") is not False:
                invalid(f"suggestions are not on: {state(p).get('smartFillOff')}")
            p.mouse.click(700, 600)
            for i, v in enumerate(left, 1):
                run(p, "cell.set", cell=f"A{i}", input=v)
            return p

        def card(p):
            t = state(p).get("targets")
            if not t:
                invalid("the page names no targets: the Accept button cannot be read")
            return "Accept" in t

        def column(p, col, n=10):
            run(p, "selection.set", range=f"{col}1:{col}{n}")
            got = dict(state(p).get("cells") or [])
            return [got.get(f"{col}{i}", "") for i in range(1, n + 1)]

        def go(p, at):
            run(p, "selection.set", range=at)
            if not wait(lambda: state(p).get("active") == at, 5):
                invalid(f"cannot select {at}")
            time.sleep(0.4)

        def fill(p, col, values, pictures=(), start=1, part="names"):
            """Types `values` down the column; the rows whose empty cell had the card before anything was typed there."""
            rows = []
            go(p, f"{col}{start}")
            for i, v in enumerate(values, start):
                if not wait(lambda: state(p).get("active") == f"{col}{i}", 5):
                    invalid(f"Enter did not go to {col}{i}: {state(p).get('active')}")
                time.sleep(0.4)
                if card(p):
                    rows.append(i)
                if i in pictures:
                    s.shot(f"{browser}-c493-{part}-{col}{i}", page=p)
                p.keyboard.type(v, delay=15)
                p.keyboard.press("Enter")
            # The page has taken the last Enter: a selection set before that would move one down.
            if not wait(lambda: state(p).get("active") == f"{col}{start + len(values)}", 5):
                invalid(f"the last Enter in column {col}: {state(p).get('active')}")
            return rows

        p = fresh(GAMES)
        for col, values in TABLE.items():
            rows = fill(p, col, values, (3, 6), part="table")
            print(f"CARDS {browser} table {col}: {len(rows)} (rows {rows})", flush=True)
            if column(p, col) != values:
                invalid(f"column {col} is not what was typed: {column(p, col)}")
            check(not rows, f"table: no card in column {col}", rows)

        p = fresh(FULL)
        rows = fill(p, "B", FIRST[:7], (3, 4, 7))
        print(f"CARDS {browser} names B: {len(rows)} (rows {rows})", flush=True)
        if 4 not in rows:
            invalid(f"no card on B4 after two real first names: the card cannot be read ({rows})")
        check(rows == [4, 5], "names: the card on the first two cells with a pattern, then quiet", rows)

        go(p, "B8")
        check(not card(p), "key: the column is quiet")
        if not card(p):
            p.keyboard.press("Control+Alt+y")
            check(wait(lambda: card(p), 5), "key: Ctrl+Alt+Y shows the card")
        p.keyboard.press("Control+Alt+y")
        check(wait(lambda: not card(p), 5) and column(p, "B") == FIRST, "key: pressed again it fills the rest", column(p, "B"))

        p = fresh(FULL)
        fill(p, "B", FIRST[:3])
        if not wait(lambda: card(p), 5):
            invalid("closed: no first card")
        click_target(p, "Dismiss") if "Dismiss" in state(p)["targets"] else click_target(p, "×")
        check(wait(lambda: not card(p), 5), "closed: the x puts the card away")
        rows = fill(p, "B", FIRST[3:7], start=4)
        check(not rows, "closed: no other card in the column", rows)

        p = fresh(FULL)
        fill(p, "B", FIRST[:3])
        if not wait(lambda: card(p), 5):
            invalid("accept: no first card")
        click_target(p, "Accept")
        check(wait(lambda: not card(p), 5) and column(p, "B") == FIRST, "accept: the column is filled", column(p, "B"))

        p.mouse.click(700, 600)
        at = state(p).get("active")
        check(at not in (None, "B1"), "smoke: a click selects a cell", at)
        p.keyboard.type("hello", delay=40)
        p.keyboard.press("Enter")
        if not wait(lambda: state(p).get("active") != at, 5):
            invalid("smoke: Enter did not leave the cell")
        run(p, "selection.set", range=at)
        check(dict(state(p).get("cells") or []).get(at) == "hello", "smoke: typing lands in the cell", state(p).get("cells"))
        before = (state(p).get("activeXY") or [0, 0])[1]
        p.mouse.wheel(0, 400)
        check(wait(lambda: (state(p).get("activeXY") or [0, -9999])[1] != before, 5), "smoke: the wheel scrolls")
        s.shot(f"{browser}-c493-end", page=p)
    print("FAIL:" if FAILS else "PASS", *FAILS, sep="\n", flush=True)
    sys.exit(1 if FAILS else 0)


main()
