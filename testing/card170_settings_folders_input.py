"""Card 170 step 3: real-input check of Settings > Folders refusal + removal warning and
Settings > Photos "Look for pictures in". Run with the browser kit (verify helper):

    starbase-browser-kit run c170-settings testing/card170_settings_folders_input.py

Needs the claude test account with: a Drive added folder A (outside My files, e.g. a server
folder given to it) that has a subfolder A/sub, and another added folder B inside a bigger folder C.
Targets come from the test hook (`settings:folders:drive:*`, `settings:photos:look:*`,
`...:picker`, `...:message`, `...:use`); state from snapshot `folders` / `photosLook`.
"""
from starbase_browser import session

with session("c170-settings", app="drive") as s:
    # 1. Refusal (frame S1): add a folder inside an added one.
    s.open_settings("Folders")
    s.click_target("settings:folders:drive:add")
    s.pick_folder_path(["A", "sub"])  # browse in the picker to A › sub and select it
    s.click_target("settings:folders:drive:use")
    s.wait_snapshot(lambda v: (v["folders"]["editor"] or {}).get("message", {}).get("tone") == "refused")
    ed = s.snapshot()["folders"]["editor"]
    assert ed["message"]["text"].startswith("This is already in Folders, inside "), ed
    assert ed["main_on"] is False, "Save stays greyed"
    s.shot("s1-refused")
    s.click_target("settings:folders:drive:cancel")

    # 2. Warning (frame S2): add C, which holds B.
    before = [r["path"] for r in s.snapshot()["folders"]["drive"]]
    s.click_target("settings:folders:drive:add")
    s.pick_folder_path(["C"])
    s.click_target("settings:folders:drive:use")
    s.wait_snapshot(lambda v: (v["folders"]["editor"] or {}).get("message", {}).get("tone") == "warning")
    ed = s.snapshot()["folders"]["editor"]
    assert ed["message"]["text"].startswith("Saving will remove "), ed
    assert ed["main"].startswith("Save and remove "), ed
    s.shot("s2-warning")
    s.click_target("settings:folders:drive:use")
    s.wait_snapshot(lambda v: (v["folders"]["undo"] or {}).get("removed", 0) >= 1)
    # Undo in the snackbar puts both lists back as they were.
    s.click_snackbar_action("Undo")
    s.wait_snapshot(lambda v: sorted(r["path"] for r in v["folders"]["drive"]) == sorted(before))

    # 3. Photos (frame S3): Look for pictures in.
    s.open_settings("Photos")
    s.click_target("settings:photos:look:only")
    s.wait_snapshot(lambda v: v["photosLook"]["mode"] == "only")
    s.shot("s3-only")
    s.click_target("settings:photos:look:all")
    s.wait_snapshot(lambda v: v["photosLook"]["mode"] == "all")
    s.wheel_main()
