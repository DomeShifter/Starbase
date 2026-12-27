#!/usr/bin/env python3
"""Downloads the fonts in app/webfonts.txt from Google Fonts as TTF (egui reads TTF/OTF, not
WOFF2) into app/webfonts/<slug>/{regular,bold,italic,bolditalic}.ttf, plus menu.ttf (only the
letters of the font's name, for the font menu). A style Google says a family lacks is
skipped (the app then draws it from the regular face). Each font's licence (OFL or Apache) is
saved beside it as LICENSE.txt, and app/webfonts/NOTICE.txt lists every font, its licence and
where it came from; a font without a licence fails the build. Run before `trunk build`.

Google and GitHub publish no checksums for these files, and a font may change when its makers improve it. So a
download is checked by what it carries itself (a font: the checksum of each of its tables; a licence: its first and last
words), and the checksum of what was saved goes into app/webfonts.json: a file that still has it isn't downloaded again.
Usage: scripts/fetch-fonts.py [--check]   (--check: only report what each family has)"""
import json, os, re, struct, sys, urllib.parse

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from download import get, intact, save, sha256  # noqa: E402

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "app")
OUT = os.path.join(ROOT, "webfonts")
KEPT = os.path.join(ROOT, "webfonts.json")  # beside the folder, not in it: the folder is served
STYLES = {"regular": "0,400", "bold": "0,700", "italic": "1,400", "bolditalic": "1,700"}
CSS = "https://fonts.googleapis.com/css2?family="
# Licence: words near its beginning, words at its end.
LICENCES = {
    "SIL Open Font License 1.1": ("SIL OPEN FONT LICENSE Version 1.1", "OTHER DEALINGS IN THE FONT SOFTWARE."),
    "Apache License 2.0": ("Apache License Version 2.0", "limitations under the License."),
    "Ubuntu Font Licence": ("UBUNTU FONT LICENCE Version 1.0", "DEALINGS IN THE FONT SOFTWARE."),
}


def slug(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def check_font(data):
    """A TTF/OTF lists its tables with their places, lengths and checksums: a cut or changed file doesn't fit them."""
    if data[:4] not in (b"\0\1\0\0", b"OTTO", b"true") or len(data) < 12:
        raise ValueError("not a TTF or OTF font")
    count = struct.unpack(">H", data[4:6])[0]
    if not count or len(data) < 12 + 16 * count:
        raise ValueError("the font is cut off")
    for i in range(count):
        tag, want, start, length = struct.unpack(">4sLLL", data[12 + 16 * i:28 + 16 * i])
        table = data[start:start + length]
        if len(table) != length:
            raise ValueError("the font is cut off")
        if tag == b"head":  # its own checksum field counts as zero
            table = table[:8] + bytes(4) + table[12:]
        table += bytes(-length % 4)
        if sum(struct.unpack(f">{len(table) // 4}L", table)) & 0xFFFFFFFF != want:
            raise ValueError(f"the font is damaged (table {tag.decode('latin-1')})")


def licence_kind(data):
    text = " ".join(data.decode("utf-8").split())
    for kind, (first, last) in LICENCES.items():
        if first in text and text.endswith(last):
            return kind
    raise ValueError("not a whole OFL, Apache or Ubuntu licence")


def font_link(css):
    m = re.search(r"url\((https://[^)]+)\)", css.decode("utf-8"))
    if not m:
        raise ValueError("the answer names no font file")
    return m.group(1)


def style(family, spec, what):
    """(font, its address), or (None, None) when the family has no such style: Google answers 400 then."""
    css = get(f"{CSS}{urllib.parse.quote(family)}:ital,wght@{spec}", what, font_link, absent=(400,))
    return (None, None) if css is None else (get(font_link(css), what, check_font), font_link(css))


def menu_face(family, menu, what):
    """The font menu shows each name in its own font, like Sheets: a tiny face holding only the letters of the name
    (Google's `text=` subset), a few KB each."""
    url = font_link(get(f"{CSS}{urllib.parse.quote(family)}&text={urllib.parse.quote(menu)}", what, font_link))
    return get(url, what, check_font), url


def licence(family, what):
    """(licence text, where it came from), or (None, None) when it is in none of the known places."""
    s = family.replace(" ", "").lower()
    for path in (f"google/fonts/main/ofl/{s}/OFL.txt", f"google/fonts/main/apache/{s}/LICENSE.txt",
                 f"google/fonts/main/ufl/{s}/UFL.txt", f"googlefonts/{s}/main/OFL.txt"):
        data = get(f"https://raw.githubusercontent.com/{path}", what, licence_kind, absent=(404,))
        if data is not None:
            return data, f"https://github.com/{path.replace('/main/', '/blob/main/', 1)}"
    return None, None


def read_kept():
    try:
        with open(KEPT, encoding="utf-8") as f:
            kept = json.load(f)
        return kept if isinstance(kept, dict) else {}
    except (OSError, ValueError):
        return {}


def main():
    check = "--check" in sys.argv
    kept = {} if check else read_kept()
    downloaded = 0

    def want(name, family, fetch):
        """What webfonts.json says about this file, downloaded first unless it is still there as it was saved.
        Its sha256 is None when the family has no such file."""
        nonlocal downloaded
        path, known = os.path.join(OUT, name), kept.get(name)
        if known and known["family"] == family and (known["sha256"] is None or intact(path, known["sha256"])):
            return known
        data, source = fetch(f"{name} ({family})")
        known = {"family": family, "from": source, "sha256": None if data is None else sha256(data)}
        if data is not None:
            known["kind"] = licence_kind(data) if name.endswith(".txt") else "font"
        if check:
            return known
        if data is not None:
            save(path, data)
            downloaded += 1
        elif os.path.exists(path):
            os.remove(path)
        if data is None and name.endswith(("/regular.ttf", "/LICENSE.txt")):
            return known  # the build fails on these: ask again next time
        kept[name] = known
        save(KEPT, (json.dumps(kept, indent=1, sort_keys=True) + "\n").encode())
        return known

    failed = []
    notice = ["Fonts served with Starbase Sheets", "",
              "Each folder holds one font family from Google Fonts and its licence (LICENSE.txt).",
              "The menu name is what Starbase Sheets calls it; the family is the font actually used.", ""]
    with open(os.path.join(ROOT, "webfonts.txt"), encoding="utf-8") as f:
        lines = [x.strip() for x in f if x.strip() and not x.startswith("#")]
    for line in lines:
        menu, family = [x.strip() for x in line.split("|")]
        have = [s for s, spec in STYLES.items()
                if want(f"{slug(menu)}/{s}.ttf", family, lambda what: style(family, spec, what))["sha256"]]
        if "regular" not in have:
            failed.append(f"{menu} (Google Fonts has no regular face of {family})")
        elif not check:
            want(f"{slug(menu)}/menu.ttf", family, lambda what: menu_face(family, menu, what))
        lic = want(f"{slug(menu)}/LICENSE.txt", family, lambda what: licence(family, what))
        kind = lic.get("kind", "missing")
        if lic["sha256"] is None:
            failed.append(f"{menu} (no licence found for {family})")
        notice.append(f"{slug(menu)}/  {menu} = {family}  ·  {kind}  ·  {lic['from']}")
        print(f"{menu:18} {family:18} {kind:28} {' '.join(have) or 'NOTHING'}")
    if failed:
        sys.exit(f"fonts missing: {', '.join(failed)}")
    if not check:
        save(os.path.join(OUT, "NOTICE.txt"), ("\n".join(notice) + "\n").encode())
        print(f"{downloaded} files downloaded, {sum(1 for k in kept.values() if k['sha256']) - downloaded} already there")


if __name__ == "__main__":
    main()
