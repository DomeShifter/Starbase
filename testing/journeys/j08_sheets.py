"""J08 smoke: new spreadsheet (Drive's New popup), type numbers + a formula (real keys), bold (real Ctrl+B), add a sheet, wait for Saved,
reopen from the file id; values, formula result, bold and both sheets are back."""
import time
from steps import check, typed, new_file
from starbase_ui import dig

JOURNEY = {"id": "J08", "app": "Sheets", "smoke": True}


A1 = (94, 177)


def cell(s, a1):
    s.hook("selection.set", range=a1); return s.snapshot("cell") or {}


def run(s):
    s.sign_in("ada")
    fid0 = new_file(s, "sheet", "J08 sheet")  # File > New / old ?new=1 links go through Drive's New popup (card 293)
    s.open("sheets", path=f"/?file={fid0}&test")
    s.click_xy(*A1)  # a real click on cell A1 (top-left of the grid in a new sheet at 1280x800)
    check(s.wait_for(lambda: s.snapshot("active") == "A1", secs=5), "click selected A1", s.snapshot("active"))
    typed("12"); s.key("Return"); typed("30"); s.key("Return"); typed("=A1+A2"); s.key("Return")
    check(s.wait_for(lambda: dig(cell(s, "A3"), "input") == "=A1+A2", secs=8), "typed formula is in A3", [dig(cell(s, a), "input") for a in ("A1", "A2", "A3", "B1")])
    check(str(dig(cell(s, "A3"), "value") or dig(cell(s, "A3"), "display")) in ("42", "42.0"), "formula result is 42", cell(s, "A3"))
    s.hook("selection.set", range="A1"); s.key("ctrl+b", settle=1)
    check(dig(s.snapshot(), "format", "bold") is True, "Ctrl+B made A1 bold", s.snapshot("format"))
    s.hook("home.insertSheet")
    check(s.wait_for(lambda: s.snapshot("saveStatus") == "Saved" and s.snapshot("fileId") and s.snapshot("saved") is not False and not s.snapshot("saveIcon") in ("saving",), secs=40), "saved (status Saved, file has an id)", (s.snapshot("saveStatus"), s.snapshot("saved"), s.snapshot("saveIcon"), s.snapshot("live")))
    fid = s.snapshot("fileId"); sheets = s.snapshot("sheets")
    s.shot("j08-before-reopen")
    s.open("sheets", path=f"/?file={fid}&test")
    check(s.snapshot("sheets") == sheets, "both sheets back (Sheet1, Sheet2)", (s.snapshot("sheets"), sheets))
    s.hook("sheet.activate", sheet=0)  # the added sheet was the active one when saved
    check(s.wait_for(lambda: dig(cell(s, "A1"), "input") == "12", secs=20), "A1 = 12 after reopen", cell(s, "A1"))
    check(dig(cell(s, "A2"), "input") == "30", "A2 = 30 after reopen")
    check(dig(cell(s, "A3"), "input") == "=A1+A2", "formula back after reopen")
    s.hook("selection.set", range="A1")
    check(dig(s.snapshot(), "format", "bold") is True, "bold back after reopen")
    check(s.snapshot("saveStatus") in ("Saved", None, ""), "no unsaved state after reopen", s.snapshot("saveStatus"))
    s.shot("j08-reopened")
    # smoke: click into the grid, type, wheel
    s.click_xy(*A1); typed("77"); s.key("Return")
    check(s.wait_for(lambda: dig(cell(s, "A1"), "input") == "77", secs=5), "typing after reopen lands in the sheet", cell(s, "A1"))
