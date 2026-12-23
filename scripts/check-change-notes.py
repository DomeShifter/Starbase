#!/usr/bin/env python3
"""Fails when changes/assemble.py would refuse a changes/*.md file at release time: no known '### Added|Changed|
Deprecated|Removed|Fixed|Security' heading first, text under a heading that isn't a '- ' entry, or no entries. It calls
assemble.py's own read_note on the files assemble.py reads. Run: python3 scripts/check-change-notes.py [--self-test]"""
import pathlib, sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "changes"))
import assemble  # noqa: E402


def problem(text, name="note.md"):
    """None when assemble.py takes the note; else what it says."""
    try:
        assemble.read_note(text, name)
    except SystemExit as e:
        return str(e.code)
    return None


def main():
    if "--self-test" in sys.argv:
        assert problem("### Fixed\n- x") is None
        assert problem("\n### Added\n- x\n  more\n\n### Fixed\n- y") is None
        assert problem("### Changed\n- x\n\nCan now: y\nArea: docs") is None
        got = assemble.read_note("### Changed\n- x\n  more. Area: here\n\nCan now: y\nArea: docs\n### Fixed\n- z", "n.md")
        assert got == {"Changed": ["- x\n  more. Area: here"], "Fixed": ["- z"]}, got  # not in the release notes
        got = assemble.read_note("### Changed\n- x\n\nData checklist:\n- 1 Identity: a\n- 2 Undo: b\n### Fixed\n- z", "n.md")
        assert got == {"Changed": ["- x"], "Fixed": ["- z"]}, got
        assert problem("### Fixed\nCan now: y\nArea: docs")
        assert problem("- x\n### Fixed\n- y")
        assert problem("Sheets now share.")
        assert problem("### Tests\n- x")
        assert problem("### Fixed\n- x\n### Tests\n- y")
        assert problem("### Changed\n\nDocs: a sentence without a dash.")
        assert problem("### Fixed\n")
        assert problem("")
        print("self-test ok")
        return 0
    bad = [f"changes/{w}" for p in assemble.fragments() if (w := problem(p.read_text(), p.name))]
    print("\n".join(bad) or "change notes ok")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
