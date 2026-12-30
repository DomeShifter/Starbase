#!/usr/bin/env python3
"""Card 497 real input: every open change in a Docs file is counted, and Accept / Reject settle only the one shown.
Three parts, each with its own file, with real clicks and keys:
count   ada makes a word bold while suggesting; bob makes another one italic and types a word. The Comments panel has one card and says
        "2 other changes". Go to, then Tools > Review suggested edits > Accept (and Reject) settles only that one. ada opens the file.
direct  ada suggests bold; bob makes the same word italic with Suggesting off (Ctrl+Z and Ctrl+Y take it back and put it back).
        After a reload Next suggestion and Reject take the bold away and leave the italic.
word    a file with Word's own marks (a deleted letter, a move, a changed colour) is opened, settled one by one, saved and opened again.
What was saved is read from the downloaded file. Read from the hook: otherChanges {count, goTo}, suggestionRows, shell.mode, selectedText.
The Word file is stardocs/app/src/testdata/word-tracked.docx when word_tracked_data.py (DOCX = its bytes) lies beside this script; else
the same paragraphs, as Word wrote them, in a file made here. SBK_BASE / SBK_BROWSER come from the browser kit; arguments name the parts.
"""
import io, os, re, secrets, subprocess, sys, time, zipfile
import json
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

try:
    from word_tracked_data import DOCX
except ImportError:
    DOCX = None

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
Q = "{" + W + "}"
MARKS = ("ins", "del", "moveFrom", "moveTo", "rPrChange", "pPrChange")
PLAIN = "".join(f"<w:p><w:r><w:t>{t}</w:t></w:r></w:p>" for t in ("alpha bravo charlie delta", "echo foxtrot"))
WORDS = (
    '<w:p><w:del w:id="1" w:author="Author"><w:r><w:delText>s</w:delText></w:r></w:del>'
    '<w:moveToRangeStart w:id="2" w:author="Author" w:name="move256509658"/><w:moveTo w:id="3" w:author="Author">'
    '<w:del w:id="4" w:author="Author"><w:r><w:delText>.</w:delText></w:r></w:del></w:moveTo></w:p>'
    '<w:p><w:moveFromRangeStart w:id="5" w:author="Author" w:name="move256509658"/><w:moveToRangeEnd w:id="2"/>'
    '<w:moveFrom w:id="6" w:author="Author"><w:ins w:id="7" w:author="Author"><w:r><w:rPr><w:rPrChange w:id="8" w:author="Author">'
    '<w:rPr><w:color w:val="FF0000"/></w:rPr></w:rPrChange></w:rPr><w:t>b</w:t></w:r></w:ins></w:moveFrom><w:moveFromRangeEnd w:id="5"/></w:p>'
)


def docx(body):
    head, pk = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', "http://schemas.openxmlformats.org/package/2006"
    main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    parts = {
        "[Content_Types].xml": f'{head}<Types xmlns="{pk}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                               f'<Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{main}"/></Types>',
        "_rels/.rels": f'{head}<Relationships xmlns="{pk}/relationships"><Relationship Id="rId1" Type="{rel}" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'{head}<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, xml in parts.items():
            z.writestr(name, xml)
    return out.getvalue()


def tree(b):
    return ET.fromstring(zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml"))


def marks(b):
    """How often each kind of mark is in the file."""
    names = [e.tag[len(Q):] for e in tree(b).iter() if e.tag.startswith(Q)]
    return {m: names.count(m) for m in MARKS if m in names}


def look(b, word):
    """(bold, italic, a formatting change is open) of the first piece of text with `word` in it."""
    for r in tree(b).iter(Q + "r"):
        if word in "".join(t.text or "" for t in r.iter(Q + "t")):
            pr = r.find(Q + "rPr")
            at = lambda n: pr.find(Q + n) if pr is not None else None  # noqa: E731
            on = lambda n: at(n) is not None and at(n).get(Q + "val") not in ("0", "false", "off")  # noqa: E731
            return on("b"), on("i"), at("rPrChange") is not None
    return None


class File:
    """One file of ada's in Drive, that bob may edit, and what a person does with it."""

    def __init__(self, s, name, data):
        self.s = s
        s.sign_in("ada")
        r = s.ctx.request.post(f"{s.base}/api/files?folder=ada&name={name}-{secrets.token_hex(3)}.docx&as_is=1", data=data)
        assert r.status < 300, f"upload {r.status} {r.text()[:120]}"
        self.id = r.json()["id"]
        r = s.ctx.request.post(f"{s.base}/api/files/{self.id}/sharing", headers={"content-type": "application/json"}, data=json.dumps({"people": {"bob": "edit"}}))
        assert r.status < 400, f"sharing {r.status} {r.text()[:120]}"

    def open(self, who):
        self.s.sign_in(who)
        self.s.open("docs", path=f"/docs/?file={self.id}&test")
        assert self.s.wait_for(lambda: self.s.snapshot("shell.pageRects") and self.s.snapshot("shell.mode"), secs=60), "not opened"
        time.sleep(2)

    def suggesting(self, on):
        self.s.hook("review.trackChanges", value=on)
        want = "suggesting" if on else "editing"
        assert self.s.wait_for(lambda: self.s.snapshot("shell.mode") == want, secs=10), f"mode {self.s.snapshot('shell.mode')}, not {want}"

    def page(self):
        """A real click below the text: the keyboard goes to the page."""
        x, y, w, _ = self.s.snapshot("shell.pageRects")[0]
        self.s.click_xy(x + w / 2, y + 450)

    def press(self, word, key):
        self.page()
        self.s.hook("select.text", text=word)
        time.sleep(0.4)
        assert (self.s.snapshot("selectedText") or "").strip() == word, f"{word} isn't selected"
        self.s.key(key, settle=1.0)

    def saved(self):
        time.sleep(1.5)
        assert self.s.wait_for(lambda: self.s.snapshot("shell.saved") == "saved" and not self.s.snapshot("dirty"), secs=40), "not saved"
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{self.id}")
        assert r.status == 200, f"download {r.status}"
        return r.body()

    def panel(self):
        self.s.click_text("menu:Tools")
        self.s.click_text("Review suggestions")
        assert self.s.wait_for(lambda: self.s.snapshot("shell.commentsPaneOpen") is True, secs=10), "the Comments panel doesn't open"
        time.sleep(1)

    def menu(self, item):
        self.s.click_text("menu:Tools")
        self.s.click_text("Review suggested edits")
        self.s.click_text(item)
        time.sleep(1)

    def counts(self):
        """The cards in the panel, and the number in its last line."""
        return len(self.s.snapshot("suggestionRows") or []), (self.s.snapshot("otherChanges") or {}).get("count", 0)

    def go_to(self):
        line = self.s.snapshot("otherChanges")
        assert line and line["goTo"], f"no Go to in the panel: {line}"
        x, y, w, h = line["goTo"]
        self.s.click_xy(x + w / 2, y + h / 2)
        time.sleep(1)
        return (self.s.snapshot("selectedText") or "").strip()


def count(s, shot):
    res, f = {}, File(s, "c497-count", docx(PLAIN))
    f.open("ada")
    f.suggesting(True)
    f.press("bravo", "ctrl+b")
    f.saved()
    f.open("bob")
    f.suggesting(True)
    f.press("delta", "ctrl+i")
    f.page()
    s.hook("select.text", text="foxtrot")
    s.key("Right", settle=0.4)
    subprocess.run(["xdotool", "type", "--delay", "60", " golf"], check=True)
    before = f.saved()
    print("  before", look(before, "bravo"), look(before, "delta"), marks(before), flush=True)
    assert look(before, "bravo") == (True, False, True) and look(before, "delta") == (False, True, True) and marks(before).get("ins") == 1, "the suggestions aren't in the file"
    f.panel()
    shot("count")
    res["one card and 2 other changes"] = f.counts() == (1, 2)
    first = f.go_to()
    res["Go to selects a changed word"] = first in ("bravo", "delta")
    f.menu("Accept suggestion")
    res["accept: one other change left"] = f.counts() == (1, 1)
    second = f.go_to()
    res["Go to selects the other word"] = {first, second} == {"bravo", "delta"}
    f.menu("Reject suggestion")
    res["reject: only the card left"] = f.counts() == (1, 0)
    after = f.saved()
    print("  after", first, look(after, first), second, look(after, second), marks(after), flush=True)
    res["the file: accepted stays, rejected goes"] = look(after, first) == (first == "bravo", first == "delta", False) and look(after, second) == (False, False, False)
    res["the file: the typed word is still a suggestion"] = marks(after) == {"ins": 1}
    f.open("ada")
    f.panel()
    res["ada sees the one card"] = f.counts() == (1, 0)
    shot("count-ada")
    return res


def direct(s, shot):
    res, f = {}, File(s, "c497-direct", docx(PLAIN))
    f.open("ada")
    f.suggesting(True)
    f.press("bravo", "ctrl+b")
    f.saved()
    f.open("bob")
    f.suggesting(False)
    f.press("bravo", "ctrl+i")
    both = f.saved()
    res["both are in the file"] = look(both, "bravo") == (True, True, True)
    s.key("ctrl+z", settle=1.0)
    res["one Ctrl+Z takes the italic back"] = look(f.saved(), "bravo") == (True, False, True)
    s.key("ctrl+y", settle=1.0)
    res["Ctrl+Y brings it again"] = look(f.saved(), "bravo") == (True, True, True)
    f.open("bob")
    f.menu("Next suggestion")
    res["Next suggestion selects the word"] = (s.snapshot("selectedText") or "").strip() == "bravo"
    shot("direct")
    f.menu("Reject suggestion")
    after = f.saved()
    print("  after Reject", look(after, "bravo"), marks(after), flush=True)
    res["Reject: the bold goes, the italic stays"] = look(after, "bravo") == (False, True, False) and marks(after) == {}
    return res


def word(s, shot):
    """The file from Word: "s" is deleted; a move, whose new place holds a deleted "."; and at its
    old place an added "b" with another colour. All are by one author."""
    data = DOCX or docx(WORDS)
    print("  the file", "from Word" if DOCX else "made here with Word's paragraphs", marks(data), flush=True)
    res = {}
    # Accepting the move takes its old place away, with the colour there. The "." is then a deletion
    # beside the "s": one card. Rejecting it leaves the "b", as added words, and its colour.
    for verb, steps, end_text in (("accept", [(1, 0, "s.", {"del": 1})], ""), ("reject", [(2, 1, "s", {"ins": 1, "del": 1, "rPrChange": 1}), (2, 0, "s", {"ins": 1, "del": 1})], "s")):
        f = File(s, f"c497-word-{verb}", data)
        f.open("ada")
        f.panel()
        shot(f"word-{verb}")
        res[f"{verb}: one card and 2 other changes"] = f.counts() == (1, 2)
        for n, (cards, others, gone, left) in enumerate(steps, 1):
            f.go_to()
            f.menu(f"{verb.capitalize()} suggestion")
            now = f.counts()
            half = f.saved()
            deleted = "".join(t.text or "" for t in tree(half).iter(Q + "delText"))
            f.open("ada")
            f.panel()
            print(f"  {verb} {n}: panel {now}, saved {marks(half)} deleted {deleted!r}, opened again {f.counts()}", flush=True)
            res[f"{verb} {n}: the panel"] = now == (cards, others)
            res[f"{verb} {n}: the file"] = marks(half) == left and deleted == gone
            res[f"{verb} {n}: opened again"] = f.counts() == (cards, others)
        for _ in range(4):
            rows = s.snapshot("suggestionRows") or []
            if not rows:
                break
            x, y, w, h = rows[0][verb]
            s.click_xy(x + w / 2, y + h / 2)
            time.sleep(1.2)
        end = f.saved()
        text = "".join(t.text or "" for t in tree(end).iter(Q + "t")).strip()
        print(f"  {verb} end: {marks(end)} {text!r}", flush=True)
        res[f"{verb}: settled, and the right text is left"] = marks(end) == {} and text == end_text
        f.open("ada")
        f.panel()
        res[f"{verb}: opened again, nothing is open"] = f.counts() == (0, 0) and not s.snapshot("settleAll")
        shot(f"word-{verb}-settled")
    return res


PARTS = {"count": count, "direct": direct, "word": word}


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    names = [a for a in sys.argv[1:] if a in PARTS] or list(PARTS)
    print(f"SBK browser: {br}", flush=True)
    bad = 0
    for name in names:
        res = {}
        try:
            with Session(br, testn=None, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                res = PARTS[name](s, lambda n: s.shot(f"{br}-{n}"))
        except Exception as e:
            res["error"] = False
            print(f"  [{br} {name}] {type(e).__name__}: {re.sub(chr(10), ' ', str(e))[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        bad += not ok
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {name}: {res}", flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
