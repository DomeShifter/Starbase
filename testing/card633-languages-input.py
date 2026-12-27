#!/usr/bin/env python3
"""Card 633, languages from one table: what a person sees of it, with a real mouse and keyboard. SBK_BROWSER = chromium or firefox.

 french   A Word file in French: the bar below says "Spelling: French ..., not checked", its spelling is not checked, the menu says that the
          document keeps its language; typed in, saved and opened again it is still French inside the file. Then English (US) is
          chosen in the menu for a selection, and Ctrl+Z brings French back.
 aussie   A Word file in Australian English is said to be checked with English (UK), "color" is marked, and the file stays en-AU.
 usual    What people had before still works: the account's en-US is used and shown, in Docs' bar and in the Settings of Docs and
          Sheets; British chosen in Sheets' Settings is saved under the same code as before.
 pictures The bar, its menu and both Settings windows: light and dark, 1200 and 1440 wide (to look at, nothing is asserted).
Run: starbase-browser-kit run JOB testing/card633-languages-input.py [CASES comma]"""
import io, os, re, sys, time, zipfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, set_theme  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
BR = os.environ.get("SBK_BROWSER") or "chromium"
CASES = ([x for x in sys.argv[1:] if not x.startswith("--")] or ["french,aussie,usual,pictures"])[0].split(",")
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PKG = "http://schemas.openxmlformats.org/package/2006"
res = []


def word_file(lang, words):
    """A Word file whose default language is `lang`."""
    parts = {
        "[Content_Types].xml": f'<Types xmlns="{PKG}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="{PKG}/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/_rels/document.xml.rels": f'<Relationships xmlns="{PKG}/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/></Relationships>',
        "word/styles.xml": f'<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:lang w:val="{lang}"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>',
        "word/document.xml": f"<w:document {W}><w:body><w:p><w:r><w:t>{words}</w:t></w:r></w:p></w:body></w:document>",
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for n, t in parts.items():
            z.writestr(n, t)
    return out.getvalue()


def languages(b):
    """Every language the .docx names for its text."""
    z = zipfile.ZipFile(io.BytesIO(b))
    return set(re.findall(r'<w:lang [^>]*w:val="([^"]+)"', "".join(z.read(n).decode() for n in ("word/styles.xml", "word/document.xml"))))


def ok(name, cond, detail=""):
    res.append(bool(cond))
    print(("PASS " if cond else "FAIL ") + f"[{BR}] {name} {'' if cond else str(detail)[:400]}", flush=True)


def run():
    with Session(BR, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        api = s.ctx.request
        T = lambda: s.snapshot("targets") or {}  # noqa: E731
        text = lambda: s.snapshot("text") or ""  # noqa: E731

        def bar():
            """What the button says. A build from before this card doesn't report it: there it was the dictionary's name or "Not checked"."""
            d = s.snapshot("shell.detailsBar") or {}
            return d.get("spelling") or {"en-GB": "Spelling: English (UK)", "en-US": "Spelling: English (US)"}.get(d.get("language"), "Spelling: Not checked")


        def usual(lang, scheme="light"):
            r = api.post(s.base + "/api/me/settings", data={"changes": {"spell": {"v": {"on": True, "lang": lang, "grammar": True}}, "scheme": {"v": scheme}}})
            s.need(r.status == 200, f"{lang} is saved to the account", r.text()[:200])

        def kept():
            return api.get(s.base + "/api/me/settings").text()

        def show(fid):
            s.open("docs", path=f"/docs/?file={fid}&test")
            s.need(s.wait_for(lambda: s.snapshot("shell.page") == "live", secs=60), "the document is open", s.snapshot("shell.page"))
            s.need(s.wait_for(lambda: s.snapshot("spell.dictionary") == "ready", secs=60), "the dictionaries are in", s.snapshot("spell"))

        def upload(lang, words):
            with s.setup():
                r = api.post(f"{s.base}/api/files?name={quote(s.unique('c633 ' + lang))}.docx&as_is=1", data=word_file(lang, words))
                s.need(r.status == 201, "the Word file is uploaded", r.text()[:200])
                fid = r.json()["id"]
                show(fid)
                s.need(s.wait_for(lambda: words in text(), secs=30), "its text shows", text()[:80])
            return fid

        inside = lambda fid: languages(api.get(f"{s.base}/api/files/{fid}").body())  # noqa: E731
        history = lambda fid: len(api.get(f"{s.base}/api/files/{fid}/history").json()["versions"])  # noqa: E731

        def type_at_end(fid, words):
            s.click_xy(640, 420)
            s.key("ctrl+End")
            s.pg.keyboard.type(words, delay=60)
            s.need(s.wait_for(lambda: text().rstrip().endswith(words.rstrip()), secs=15), "it is typed", text()[-60:])
            c = s.snapshot("caret") or {}
            return c["x"] - 14, c["y"] + (c.get("h") or 16) / 2

        def marked(xy):
            """Whether the word there is marked: its menu offers to ignore it."""
            for _ in range(3):
                s.right_click_xy(*xy)
                got = s.wait_for(lambda: "context: Ignore All" in T(), secs=3)
                s.key("Escape")
                if got:
                    return True
                time.sleep(1.5)
            return False

        def doc_settings():
            s.click_text("menu:File")
            time.sleep(0.5)
            s.click_text("Settings")
            s.click_text("settings:section:spelling")
            s.need_text("spell:language")

        def sheet_settings():
            s.open("sheets")
            s.click_xy(71, 44)
            time.sleep(0.5)
            s.click_text("Settings")
            s.click_text("settings:section:spelling")
            s.need_text("select:spell_lang")

        with s.setup():
            s.sign_in("ada")
            usual("en-GB")

        if "french" in CASES:
            fid = upload("fr-FR", "Bonjour tout le monde")
            at = type_at_end(fid, " chaque semaine")
            s.pg.keyboard.press("Enter")
            time.sleep(1)
            ok("french: the bar names the language and says it isn't checked", s.wait_for(lambda: re.fullmatch(r"Spelling: French.*, not checked", bar() or ""), 10), bar())
            ok("french: nothing is marked", not marked(at))
            s.click_text("details bar: language")
            time.sleep(0.8)
            ok("french: the menu says it keeps its language", "details bar: no dictionary" in T(), [k for k in T() if "language" in k])
            s.shot(f"{BR}-french-menu")
            s.key("Escape")
            ok("french: saved", s.wait_for(lambda: history(fid) >= 1, 60))
            time.sleep(3)
            ok("french: the file is still French", inside(fid) == {"fr-FR"}, inside(fid))
            show(fid)
            ok("french: opened again, the same", s.wait_for(lambda: "French" in (bar() or ""), 10) and inside(fid) == {"fr-FR"}, (bar(), inside(fid)))
            s.click_xy(640, 420)
            s.key("ctrl+a")
            s.click_text("details bar: language")
            s.click_text("details bar language: English (US)")
            ok("french: English (US) chosen for it", s.wait_for(lambda: s.snapshot("shell.detailsBar.language") == "en-US", 10), s.snapshot("shell.detailsBar"))
            s.key("ctrl+z")
            ok("french: Ctrl+Z brings French back", s.wait_for(lambda: "French" in (bar() or ""), 10), bar())

        if "aussie" in CASES:
            fid = upload("en-AU", "Morning by the harbour")
            at = type_at_end(fid, " color")
            s.pg.keyboard.press("Enter")
            time.sleep(1)
            ok("aussie: the bar names the dictionary that checks it", s.wait_for(lambda: bar() == "Spelling: English (UK)", 10), bar())
            ok("aussie: color is marked", marked(at))
            ok("aussie: saved, and still Australian", s.wait_for(lambda: history(fid) >= 1, 60) and (time.sleep(3) or inside(fid) == {"en-AU"}), inside(fid))

        if "usual" in CASES:
            usual("en-US")
            fid = upload("en-US", "Good morning")
            ok("usual: Docs' bar says American", s.wait_for(lambda: bar() == "Spelling: English (US)", 10), bar())
            s.click_text("details bar: language")
            time.sleep(0.8)
            ok("usual: the menu offers both", "details bar language: English (US)" in T() and "details bar language: English (UK)" in T(), [k for k in T() if "English" in k])
            s.key("Escape")
            doc_settings()
            ok("usual: Docs' Settings shows it", s.snapshot("spell.defaultLanguage") == "en-US" and "spell:language" in T(), s.snapshot("spell.defaultLanguage"))
            sheet_settings()
            ok("usual: Sheets' Settings shows it", s.wait_for(lambda: s.snapshot("spell.lang") == "en-US", 15), s.snapshot("spell"))
            s.click_text("select:spell_lang")
            s.click_text("select:spell_lang:British English (UK)")
            ok("usual: British is saved under its old code", s.wait_for(lambda: re.search(r'"lang"\s*:\s*"en-GB"', kept()), 15), kept())

        if "pictures" in CASES:
            docs = {"french": upload("fr-FR", "Bonjour tout le monde"), "american": upload("en-US", "Good morning")}
            for theme in ("light", "dark"):
                usual("en-GB", theme)
                set_theme(s.ctx, theme == "dark")
                s.theme = theme  # every open() then proves it
                for w in (1200, 1440):
                    s.pg.set_viewport_size({"width": w, "height": 800})
                    tag = f"{BR}-{theme}-{w}"
                    for name, fid in docs.items():
                        show(fid)
                        time.sleep(1.5)
                        s.click_text("details bar: language")
                        time.sleep(0.8)
                        s.shot(f"{tag}-docs-{name}")
                        s.key("Escape")
                    doc_settings()
                    s.click_text("spell:language")
                    time.sleep(0.8)
                    s.shot(f"{tag}-docs-settings")
                    sheet_settings()
                    time.sleep(1)
                    s.click_text("select:spell_lang")
                    time.sleep(0.8)
                    s.shot(f"{tag}-sheets-settings")


if __name__ == "__main__":
    run()
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if all(res) else 1)
