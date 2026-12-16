#!/usr/bin/env python3
"""Fails when a changes/*.md file does not start with a '### Added|Changed|Deprecated|Removed|Fixed|Security'
heading (changes/assemble.py refuses such a file at release time). README.md is skipped.
Run: python3 scripts/check-change-notes.py [--self-test]"""
import pathlib, re, sys

HEAD = re.compile(r"^###\s+(Added|Changed|Deprecated|Removed|Fixed|Security)\s*$")


def problem(text):
    """None when the note starts with a known heading (first non-empty line); else why not."""
    for line in text.splitlines():
        if line.strip():
            return None if HEAD.match(line) else "first line is not a '### Added|Changed|Fixed|Removed|Security' heading"
    return "empty file"


def main():
    if "--self-test" in sys.argv:
        assert problem("### Fixed\n- x") is None
        assert problem("\n### Added\n- x") is None
        assert problem("- x\n### Fixed\n- y")
        assert problem("Sheets now share.")
        assert problem("### Tests\n- x")
        assert problem("")
        print("self-test ok")
        return 0
    root = pathlib.Path(__file__).resolve().parent.parent / "changes"
    bad = [f"changes/{p.name}: {w}" for p in sorted(root.glob("*.md")) if p.name != "README.md" and (w := problem(p.read_text()))]
    print("\n".join(bad) or "change notes ok")
    return 1 if bad else 0


sys.exit(main())
