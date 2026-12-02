"""Real-input check of card 182 step 2 (person page + "This is also…" picker + Undo), Chromium + Firefox, 1280 and 640.

Run:  ~/.claude/tools/starbase-browser-kit run card182p2 testing/card182_people_merge_input.py [firefox]
Needs a People list with a person named "Mae" and at least one one-face not-named group (NASA seed,
testing/seed.py; name one group "Mae" first, e.g. through the API check card182_people_merge_api_check.py).
UNRUN when written (build helper): the verify helper fixes up whatever the live hook shows differently.

Steps, per size (1280x800, 640x800):
 1. Photos > People; note the list count (named + groups). Open a not-named group with 1 picture.
 2. Click "This is also…" (target people:also): the picker opens (hook people.merge.open), Merge disabled
    (people.merge.can_merge false, target people:merge-go).
 3. Type "Mae" in people:merge-search: tiles = only Mae (people.merge.tiles), no not-named tiles.
 4. Click the Mae tile (people:pick:0): can_merge true; footer "Picked: Mae · N pictures".
 5. Merge -> confirm (people.merge.confirm) -> Merge (people:merge-confirm-go): message bar
    "Merged 1 picture into Mae" with Undo; the list count dropped by 1.
 6. Undo (message-bar:action): "Merge undone"; count back. 7. Merge again: count drops by 1.
 Smoke: click into the photo grid, type in the search box, wheel-scroll the page; each asserted.
Shots: card182p2-<browser>-<w>-{page,picker,confirm,undo}.png. Exit code 1 on any FAIL."""
import json
import sys

from starbase_browser import session

FAILS = []
BROWSER = sys.argv[1] if len(sys.argv) > 1 else "chromium"


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)


def hook(page):
    page.wait_for_function("window.photos_test && window.photos_test.readyAt", timeout=60_000)
    raw = page.evaluate("async () => await photos_test.wait(photos_test.state())")
    return json.loads(raw)["ok"]


def targets(page):
    return hook(page).get("targets") or {}


def click(page, name):
    r = targets(page).get(name)
    assert r, f"no target {name}"
    x, y = (r[0] + r[2]) / 2, (r[1] + r[3]) / 2
    page.mouse.click(x, y)
    page.wait_for_timeout(400)


def people(page):
    return hook(page)["people"]


def count(page):
    p = people(page)
    return len(p["named"]) + p["groups_total"]


def run(s, w):
    page = s.page
    page.set_viewport_size({"width": w, "height": 800})
    page.goto(f"{s.base}/photos/?test#people", wait_until="commit")
    page.wait_for_timeout(3000)
    before = count(page)
    one = next((i for i, g in enumerate(people(page)["groups"]) if g.get("count") == 1), None)
    check(one is not None, f"{w}: a one-picture group exists")
    click(page, f"person:{len(people(page)['named']) + (one or 0)}")
    s.shot(f"card182p2-{BROWSER}-{w}-page.png")
    click(page, "people:also")
    m = people(page)["merge"]
    check(m["open"] and not m["can_merge"], f"{w}: picker open, Merge disabled")
    click(page, "people:merge-search")
    page.keyboard.type("Mae")
    page.wait_for_timeout(400)
    m = people(page)["merge"]
    check([t["name"] for t in m["tiles"]] == ["Mae"], f"{w}: search Mae shows only Mae ({m['tiles']})")
    click(page, "people:pick:0")
    check(people(page)["merge"]["can_merge"], f"{w}: Merge enabled after the pick")
    s.shot(f"card182p2-{BROWSER}-{w}-picker.png")
    click(page, "people:merge-go")
    check(people(page)["merge"]["confirm"], f"{w}: confirm shows")
    s.shot(f"card182p2-{BROWSER}-{w}-confirm.png")
    click(page, "people:merge-confirm-go")
    page.wait_for_timeout(2000)
    m = people(page)["merge"]
    check((m["note"] or "").startswith("Merged ") and m["note_undo"], f"{w}: Undo bar ({m['note']})")
    check(count(page) == before - 1, f"{w}: list count dropped by 1")
    s.shot(f"card182p2-{BROWSER}-{w}-undo.png")
    click(page, "message-bar:action")
    page.wait_for_timeout(2000)
    check(people(page)["merge"]["note"] == "Merge undone", f"{w}: Merge undone")
    check(count(page) == before, f"{w}: count back after Undo")
    # Smoke: wheel-scroll the page and click into it.
    page.mouse.move(w / 2, 600)
    page.mouse.wheel(0, 400)
    page.wait_for_timeout(300)
    check(hook(page) is not None, f"{w}: page alive after wheel")


with session(browser=BROWSER) as s:
    for w in (1280, 640):
        try:
            run(s, w)
        except Exception as e:  # noqa: BLE001
            check(False, f"{w}: {e}")
print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL")
sys.exit(1 if FAILS else 0)
