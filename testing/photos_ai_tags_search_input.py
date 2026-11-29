#!/usr/bin/env python3
# Last updated: 2026-11-29T22:34:22Z
"""Real-input check of Photos search over own labels and AI tags (card 31, step 7). UNRUN draft.
Run like photos_ai_tags_input.py:  photos_ai_tags_search_input.py http://<host>:<port> --browser chromium|firefox --db <index.sqlite> [--container sstestN]
Steps: ada uploads p1.jpg (AI tag "kayak" seeded in the index, AI tags on) and p2.jpg (own label "kayak trip" via PUT api/photos/info).
 1. Photo Mode, click target photo-search, type "kaya": snapshot home.photos.searchHits == ["p2.jpg", "p1.jpg"] (own label first).
 2. Remove p1's AI tag (POST api/photos/tags/ID/remove {"word":"kayak"}), reload, search "kayak": hits == ["p2.jpg"].
 3. Re-seed the tag, turn AI tags off (index setting ai_tags=off), reload, search "kayak": hits == ["p2.jpg"].
Screenshot <browser>-ai-search (Photos is dark only)."""
import os, sys, time, urllib.parse
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import photos_ai_tags_input as base_kit  # Api, edit_db, BASE_JPEG, arg, ui

# TODO (verify helper): mirror base_kit.main(): upload p1/p2 into a new folder (as_is=1), enable Photos, seed via
# base_kit.edit_db, then per step: S.open("drive"); S.hook("home:folder", path=folder); S.hook("home:photos", on=True);
# S.click_text("photo-search"); S.pg.keyboard.type(word); hits = (S.snapshot("home.photos") or {}).get("searchHits").
if __name__ == "__main__":
    print("FAIL not written yet: see the steps in the docstring", flush=True); sys.exit(2)
