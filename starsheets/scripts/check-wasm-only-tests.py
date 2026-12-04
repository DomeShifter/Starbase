#!/usr/bin/env python3
"""Fails when a file that is only compiled for the browser (reached through a
#[cfg(target_arch = "wasm32")] mod line) holds more #[test] functions than the ratchet in
scripts/wasm-only-tests.txt allows: those tests never run in the native test job (card 165).
Fix: move the logic into a module that compiles everywhere (see home/kanban_model.rs).
  check-wasm-only-tests.py           check
  check-wasm-only-tests.py --write   rewrite the ratchet (only to LOWER it: a new entry is a failure to explain)
"""
import re, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "app" / "src"
RATCHET = ROOT / "scripts" / "wasm-only-tests.txt"
GATE = re.compile(r'^\s*#\[cfg\((?:all\()?target_arch = "wasm32"')
MOD = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;')


def child(path, name):
    base = path.parent if path.name in ("mod.rs", "main.rs", "lib.rs") else path.parent / path.stem
    for c in (base / f"{name}.rs", base / name / "mod.rs"):
        if c.exists():
            return c
    return None


def tests_in(path, seen):
    """#[test] count of this file and every module file below it."""
    if path in seen:
        return 0
    seen.add(path)
    text = path.read_text().split("\n")
    n = sum(1 for l in text if l.strip() == "#[test]")
    for l in text:
        m = MOD.match(l)
        if m and (c := child(path, m.group(1))):
            n += tests_in(c, seen)
    return n


def walk(path, gated, found, seen):
    if path in seen:
        return
    seen.add(path)
    lines = path.read_text().split("\n")
    for i, l in enumerate(lines):
        m = MOD.match(l)
        if not m:
            continue
        c = child(path, m.group(1))
        if c is None:
            continue
        g = gated or (i > 0 and GATE.match(lines[i - 1]) is not None)
        if g:
            found[str(c.relative_to(ROOT))] = tests_in(c, set())
        else:
            walk(c, False, found, seen)


found = {}
for root in ("main.rs", "lib.rs"):
    if (SRC / root).exists():
        walk(SRC / root, False, found, set())
# Count each gated file's own tests only once: drop files nested inside another gated file.
found = {k: v for k, v in found.items() if v}
if "--write" in sys.argv:
    RATCHET.write_text("".join(f"{k} {v}\n" for k, v in sorted(found.items())))
    print(f"wrote {len(found)} entries")
    sys.exit(0)
allowed = {}
for line in RATCHET.read_text().split("\n"):
    if line.strip():
        k, v = line.rsplit(" ", 1)
        allowed[k] = int(v)
bad = [f"{k}: {v} tests that never run (allowed {allowed.get(k, 0)}): move the logic to a native module" for k, v in sorted(found.items()) if v > allowed.get(k, 0)]
print(f"wasm-only test files: {len(found)}, tests that never run: {sum(found.values())}")
if bad:
    print("\n".join(bad))
    sys.exit(1)
