#!/usr/bin/env python3
"""Word check (card #93): fails when a user-facing string in the browser apps uses a word the
design guide section 6 lists under "Not this": Trash, Recycle bin, Deleted items, Permanently
delete / Delete permanently, Purge, Undelete, Preferences, Revisions, and "Delete" as a file action
(use "Move to bin", and "Delete forever" only inside the Bin).
Not flagged on purpose: "Duplicate slide", "Duplicate" (slides, sheet tabs), "Duplicates" (Photos view),
"Remove duplicates" (Sheets), and "Delete row/column/chart/album/..." (in-file actions).
Skipped: desktop-only files (native.rs, localstore.rs), test code, log/assert/print lines, comments.
Any other justified case goes in testing/design_words_allow.txt as `path | word | reason` (one per line).
Run from anywhere: python3 testing/design_words.py. Exit 1 on a hit."""
import pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DIRS = ["starsheets/app/src", "stardocs/app/src", "slides/app/src",
        "starsheets/crates/design/src", "starsheets/crates/cmdsearch/src", "starsheets/crates/templates/src"]
SKIP_FILES = {"native.rs", "localstore.rs", "tests.rs"}
SKIP_LINE = re.compile(r"\b(log::|assert|debug_assert|println!|eprintln!|panic!|unreachable!|todo!)")
NOT_THIS = [
    ("Trash", r"\btrash(ed)?\b"),
    ("Recycle bin", r"\brecycle[ -]?bin\b"),
    ("Deleted items", r"\bdeleted items\b"),
    ("Permanently delete", r"\bpermanently delet\w*|\bdelete permanently\b"),
    ("Purge", r"\bpurge\b"),
    ("Undelete", r"\bundelete\b"),
    ("Preferences", r"\bpreferences\b"),
    ("Revisions", r"\brevisions?\b"),
    ("Delete (file action)", r"\bdelete (the |this |selected |these )?(files?|folders?|photos?|pictures?|videos?|images?|documents?|uploads?)\b"),
]
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')


def allowed():
    out = set()
    f = ROOT / "testing/design_words_allow.txt"
    if f.exists():
        for line in f.read_text().splitlines():
            if line.strip() and not line.startswith("#"):
                parts = [p.strip() for p in line.split("|")]
                if len(parts) < 3 or not parts[2]:
                    sys.exit(f"design_words_allow.txt: every line needs `path | word | reason`: {line!r}")
                out.add((parts[0], parts[1]))
    return out


def scan():
    allow, hits = allowed(), []
    for d in DIRS:
        base = ROOT / d
        if not base.is_dir():
            continue
        for f in sorted(base.rglob("*.rs")):
            if f.name in SKIP_FILES or f.name.endswith("_tests.rs") or "tests" in f.parts[-2:-1]:
                continue
            rel = f.relative_to(ROOT).as_posix()
            for n, line in enumerate(f.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                if line.strip().startswith("#[cfg(test)]"):
                    break  # test module runs to the end of the file
                if line.lstrip().startswith("//") or SKIP_LINE.search(line):
                    continue
                for m in STRING.finditer(line):
                    for name, rx in NOT_THIS:
                        if re.search(rx, m.group(1), re.I) and (rel, name) not in allow:
                            hits.append(f"{rel}:{n}: {name}: {m.group(0)[:80]}")
    return hits


if __name__ == "__main__":
    hits = scan()
    for h in hits:
        print(h)
    if hits:
        print(f"\n{len(hits)} word(s) from the design guide's \"Not this\" list (section 6). Use the \"Use this\" word, or add a reason line to testing/design_words_allow.txt.")
        sys.exit(1)
    print("design_words: ok")
