#!/usr/bin/env python3
"""Real-input check of the Photos polish: empty-folder offers, no rule left of the pictures,
and the timeline slider's date bubble on hover.

Run (needs Pillow for the fixtures: use a venv python):
    python3 testing/photos-polish-input.py --testn <n> [--browser chromium|firefox]

What it makes (as the ada test account, removed from the settings afterwards):
    polish-<time>/            empty, becomes the Photos root for the run
    polish-<time>/Inner/      the "dates" fixture pictures (bytes made unique per run)
    polish-<time>/Hollow/     empty, no subfolders
"""

import argparse
import os
from pathlib import Path
import sys
import tempfile
import time
from urllib.parse import urlencode

sys.path.insert(0, str(Path.home() / ".claude/tools"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from starbase_ui import Session, ship_and_run

SUB = "Show photos in subfolders"
ALL = "Show all photos"
PREFIX = "fixture--"


def targets(session):
    return session.snapshot("targets") or {}


def api(session, method, path, data=None, /, **query):
    url = f"{session.base}/{path}" + ("?" + urlencode(query) if query else "")
    kw = {"method": method}
    if isinstance(data, bytes):
        kw.update(data=data, headers={"content-type": "application/octet-stream"})
    elif data is not None:
        kw.update(data=data)
    response = session.pg.request.fetch(url, **kw)
    assert response.ok, f"{method} {path} {query} returned HTTP {response.status}: {response.text()[:200]}"
    try:
        return response.json()
    except Exception:
        return {}


def photos(session, key):
    return session.snapshot(f"home.photos.{key}")


def expect_folder(session, path):
    assert session.wait_for(lambda: photos(session, "folder") == path and photos(session, "loading") is False, secs=60), (
        f"Photos did not open {path}: {photos(session, 'folder')}"
    )


def expect_offers(session, want, what):
    got = session.wait_for(lambda: photos(session, "empty.offers") == want and photos(session, "count") == 0, secs=30)
    assert got, f"{what}: offers {photos(session, 'empty.offers')} (below {photos(session, 'empty.below')}), wanted {want}"
    shown = targets(session)
    for label in (SUB, ALL):
        assert (f"empty:{label}" in shown) == (label in want), f"{what}: button {label!r} drawn wrongly: {sorted(shown)}"
    assert "empty:or" in shown and "empty:Upload" in shown, f"{what}: OR divider or Upload missing: {sorted(shown)}"
    # Stacked and centred: Upload, OR, then the offers in order.
    column = [shown["empty:Upload"], shown["empty:or"]] + [shown[f"empty:{label}"] for label in want]
    ys = [p[1] for p in column]
    assert ys == sorted(ys) and len(set(ys)) == len(ys), f"{what}: not stacked top to bottom: {column}"
    assert max(p[0] for p in column) - min(p[0] for p in column) < 3, f"{what}: not centred on one axis: {column}"


def setup(session, files):
    name = f"polish-{int(time.time())}"
    root = api(session, "POST", "api/folders", name=name).get("path") or name
    inner = api(session, "POST", "api/folders", path=root, name="Inner").get("path") or f"{root}/Inner"
    hollow = api(session, "POST", "api/folders", path=root, name="Hollow").get("path") or f"{root}/Hollow"
    for n, data in files.items():
        # Unique bytes per run: Photos stores identical files once.
        api(session, "POST", "api/files", data + os.urandom(8), folder=inner, name=n, as_is=1)
    api(session, "POST", "api/photos/enable", folder=root)

    def indexed():
        rows = api(session, "GET", "api/photos", folder=root, sub=1).get("photos", [])
        return len(rows) == len(files) and all(r.get("state") != "pending" for r in rows)

    assert session.wait_for(indexed, secs=180, every=2), "Photos did not index the fixture pictures"
    return name, root, inner, hollow


def open_photos(session, root, name):
    # Drive offers its Photos switch only inside a folder that itself holds pictures, so walk to Inner first.
    session.open("drive")
    if "photo-exit" not in targets(session):
        for item in (f"item:{name}", "item:Inner"):
            assert session.wait_text(item), f"Drive did not list {item}: {sorted(targets(session))}"
            session.double_click_text(item)
        assert session.wait_text("drive:photo_mode"), f"Drive did not offer Photos in Inner: {sorted(targets(session))}"
        session.click_text("drive:photo_mode")
    assert session.wait_text("photo-exit"), "Photo Mode did not open"
    # Photo Mode opens on the Drive folder it came from: step up to the (empty) root in the folder tree.
    if photos(session, "folder") != root:
        session.click_text("Photos")
        assert session.wait_text(f"photos:folder:{root}"), f"no tree row for {root}: {sorted(targets(session))}"
        session.click_text(f"photos:folder:{root}")
    expect_folder(session, root)


def check_empty_state(session, root, hollow, n):
    # 1. An empty folder whose subfolder holds pictures: both offers.
    expect_offers(session, [SUB, ALL], "empty folder above pictures")
    assert photos(session, "empty.below") == n, f"below = {photos(session, 'empty.below')}, uploaded {n}"
    session.shot("empty-with-subfolders")

    # 2. An empty folder with nothing below: only "Show all photos".
    session.click_text("Photos")
    assert session.wait_text(f"photos:folder:{hollow}"), f"no tree row for {hollow}: {sorted(targets(session))}"
    session.click_text(f"photos:folder:{hollow}")
    expect_folder(session, hollow)
    expect_offers(session, [ALL], "empty folder with nothing below")
    assert photos(session, "empty.below") == 0
    session.shot("empty-leaf")

    # 3. "Show all photos" switches to Everything and the pictures appear.
    session.click_text(f"empty:{ALL}")
    assert session.wait_for(lambda: photos(session, "scope") == "Everything" and (photos(session, "count") or 0) >= n, secs=60), (
        f"Show all photos: scope {photos(session, 'scope')}, count {photos(session, 'count')}"
    )
    assert photos(session, "empty.offers") == []

    # 4. Back in the empty parent, "Show photos in subfolders" lists exactly the subfolder's pictures.
    session.click_text(f"photos:folder:{root}")
    expect_folder(session, root)
    assert session.wait_for(lambda: photos(session, "scope") == "This folder"), photos(session, "scope")
    expect_offers(session, [SUB, ALL], "back in the empty folder")
    session.click_text(f"empty:{SUB}")
    assert session.wait_for(lambda: photos(session, "scope") == "This folder and subfolders" and photos(session, "count") == n, secs=60), (
        f"Show photos in subfolders: scope {photos(session, 'scope')}, count {photos(session, 'count')} (wanted {n})"
    )
    assert photos(session, "empty.offers") == [] and "empty:or" not in targets(session)
    session.shot("subfolders-shown")  # also the look check: no thin grey rule left of the pictures


def check_timeline_hover(session, n):
    session.click_text("Timeline")
    assert session.wait_for(lambda: photos(session, "loading") is False and photos(session, "timeline.scrub") is not None or photos(session, "empty.offers"), secs=60)
    if photos(session, "count") == 0 and SUB in (photos(session, "empty.offers") or []):
        session.click_text(f"empty:{SUB}")
    scrub = session.wait_for(lambda: photos(session, "timeline.scrub"), secs=60)
    months = photos(session, "timeline.months") or []
    assert scrub and months, f"timeline did not draw: scrub {scrub}, months {months}"
    labels = [m[0] for m in months]
    x = (scrub[0] + scrub[2]) / 2
    top, height = scrub[1], scrub[3] - scrub[1]
    assert photos(session, "timeline.bubble") is None, "a bubble before the pointer came near"
    before = photos(session, "timeline.offset")

    # Hover only (no button): the bubble names a month, nothing scrolls.
    seen = []
    for f in (0.15, 0.5, 0.85):
        session._at(x, top + height * f)
        label = session.wait_for(lambda: photos(session, "timeline.bubble"), secs=10)
        assert label in labels, f"hover at {f}: bubble {label!r}, months {labels}"
        assert photos(session, "timeline.bubbleHover") is True
        seen.append(label)
    # The slider maps its height onto the pictures, so the bubbles walk down the months in order (newest first).
    at = [labels.index(label) for label in seen]
    assert at == sorted(at) and (len(labels) < 3 or at[0] < at[-1]), f"hover bubbles {seen} do not follow the months {labels}"
    assert at[0] <= len(labels) // 3 and at[-1] >= len(labels) - 1 - len(labels) // 3, f"hover bubbles {seen} are off the pointer's height: {labels}"
    assert photos(session, "timeline.offset") == before, "hovering scrolled the timeline"
    session.shot("timeline-hover-bubble")

    # Pointer away: the bubble goes.
    session._at(scrub[0] - 300, top + height * 0.5)
    assert session.wait_for(lambda: photos(session, "timeline.bubble") is None, secs=10), "the bubble stayed after the pointer left"
    assert photos(session, "timeline.bubbleHover") is False

    # Clicking still jumps (when there is anything to scroll).
    session.click_xy(x, top + height * 0.95)
    if (photos(session, "timeline.total") or 0) > height + 80:
        assert session.wait_for(lambda: photos(session, "timeline.offset") > before, secs=10), "a click on the slider no longer jumps"
    print(f"  timeline: {len(labels)} months, hover bubbles {seen}, {n} pictures", flush=True)


def check(browser, testn, files):
    with Session(browser, testn=testn) as session:
        session.sign_in("ada")
        session.open("drive")
        initial = api(session, "GET", "api/library-roots")
        name, root, inner, hollow = setup(session, files)
        try:
            chosen = api(session, "PUT", "api/library-roots", {"my_files": None, "photos": {"folder": name}})
            root = (chosen.get("roots") or {}).get("photos") or root
            hollow = f"{root}/Hollow"
            open_photos(session, root, name)
            check_empty_state(session, root, hollow, len(files))
            check_timeline_hover(session, len(files))
        finally:
            api(session, "PUT", "api/library-roots", initial.get("selected"))
    print(f"PASS {browser}: empty-folder offers ({len(files)} pictures below), timeline hover bubble.", flush=True)


def fixture_files():
    import fixtures

    with tempfile.TemporaryDirectory() as tmp:
        return {PREFIX + n: Path(tmp, n).read_bytes() for n in fixtures.photos(tmp, "dates")}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = Path.home() / ".cache/starbase-shots/photos-polish"
        shots.mkdir(parents=True, exist_ok=True)
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-polish-input", extra=fixture_files(), env="set -o pipefail &&", shots_to=str(shots)))
    here = Path(__file__).resolve().parent
    files = {p.name[len(PREFIX):]: p.read_bytes() for p in sorted(here.glob(PREFIX + "*"))}
    assert files, "no fixture pictures were shipped next to the script"
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn, files)
