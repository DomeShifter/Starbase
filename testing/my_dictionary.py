"""The window "My dictionary" (card 634) for browser scripts that work with `starbase_ui.Session`: with it open, add a
word, remove one, Undo, and leave it and Settings. Real mouse and keyboard only."""
import time


def _targets(s):
    return s.snapshot("targets") or {}


def open_window(s, ready="dict:add"):
    """From Settings > Spelling."""
    s.click_text("spell:dictionary")
    s.need_text(ready)
    time.sleep(0.5)


def add(s, word):
    """"Add a word", the word, Enter; the line is closed again."""
    s.click_text("dict:add")
    s.need_text("dict:line")
    s.pg.keyboard.type(word, delay=40)
    s.pg.keyboard.press("Enter")
    time.sleep(0.4)
    s.pg.keyboard.press("Escape")
    time.sleep(0.4)


def over(s, word):
    """Puts the pointer on the word's row, as somebody who looks for its buttons."""
    s.need_text(f"dict:row:{word}")
    x, y = _targets(s)[f"dict:row:{word}"][:2]
    s.pg.mouse.move(x - 40, y)
    s.pg.mouse.move(x, y, steps=3)
    time.sleep(0.4)


def remove(s, word):
    over(s, word)
    s.click_text(f"dict:delete:{word}")


def undo(s):
    s.click_text("dict:undo")


def close_window(s):
    s.click_text("dict:close")
    time.sleep(0.5)
