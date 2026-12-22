#!/usr/bin/env python3
"""Fails when a crate in crates/ is missing from the package list the checks run on (card 352).
Four crates were in no list, so their tests never ran before a merge. The list is SS_CRATES in
.github/workflows/starsheets.yml; the Test, Formatting, Clippy and debug build steps all use it.
  check-ci-packages.py                 check the workflow's list
  check-ci-packages.py --list "-p a …" also check another list (the build box's own)
  check-ci-packages.py --ran LOG       read the output of the Test step: every crate's tests ran, and the
                                       app's Kanban tests are in it (card 165); prints the counts
  check-ci-packages.py --self-test     prove that a missing crate is reported
Fix: add "-p <package name>" for the new crate to the list named in the message.
"""
import pathlib, re, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOW = ROOT.parent / ".github" / "workflows" / "starsheets.yml"
# Every step that must run on the whole list.
USES = ["cargo test -p starsheets $SS_CRATES", "cargo fmt -p starsheets $SS_CRATES --check",
        "cargo clippy $SS_CRATES --all-targets", "cargo build -p starsheets $SS_CRATES"]


def crates(root):
    """{folder: package name}; a folder holding files but no readable package name is an error."""
    found, errors = {}, []
    for d in sorted((root / "crates").iterdir()):
        if not d.is_dir() or not any(p.is_file() for p in d.rglob("*")):
            continue
        toml = d / "Cargo.toml"
        m = re.search(r'^\[package\][^\[]*?^name\s*=\s*"([^"]+)"', toml.read_text(), re.M | re.S) if toml.is_file() else None
        if m:
            found[d.name] = m.group(1)
        else:
            errors.append(f"crates/{d.name}: no package name in its Cargo.toml")
    return found, errors


def missing(found, flags, where):
    listed = set(re.findall(r"-p\s+(\S+)", flags))
    return [f"crates/{d}: package {n} is not in {where}" for d, n in found.items() if n not in listed]


def check(root, workflow, extra):
    found, errors = crates(root)
    if not found:
        errors.append("no crates found")
    text = workflow.read_text()
    m = re.search(r"^  SS_CRATES: >-\n((?:    .*\n)+)", text, re.M)
    if m:
        errors += missing(found, m.group(1), "SS_CRATES (.github/workflows/starsheets.yml)")
    else:
        errors.append("starsheets.yml: SS_CRATES not found")
    errors += [f"starsheets.yml: no step runs `{u}`" for u in USES if u not in text]
    if extra is not None:
        errors += missing(found, extra, "the list given with --list")
    return found, errors


def sections(log):
    """{test program: (tests run, names)} from `cargo test` output (2>&1)."""
    out, cur = {}, None
    for line in re.sub(r"\x1b\[[0-9;]*m", "", log).splitlines():
        if m := re.match(r"\s+Running .*[/\\]([\w-]+)-[0-9a-f]+(?:\.exe)?\)$", line):
            cur = m.group(1)
        elif m := re.match(r"\s+Doc-tests (\S+)", line):
            cur = "doc-tests " + m.group(1)
        else:
            if cur and (m := re.match(r"test (\S+).* \.\.\. ", line)):
                out.setdefault(cur, [0, []])[1].append(m.group(1))
            if cur and (m := re.match(r"test result: .* (\d+) passed; (\d+) failed", line)):
                out.setdefault(cur, [0, []])[0] += int(m.group(1)) + int(m.group(2))
    return out


def ran(found, log):
    """(summary lines, errors): a crate with no test program in the log, or none that ran a test, is an error."""
    got = sections(log)
    names = {n: n.replace("-", "_") for n in ["starsheets", *found.values()]}
    errors = [f"no test of {n} ran" for n, p in names.items() if not got.get(p, [0])[0]]
    kanban = sum("kanban" in t for t in got.get("starsheets", [0, []])[1])
    if kanban < 12:
        errors.append(f"fewer than 12 Kanban tests ran natively ({kanban})")
    total = sum(n for n, _ in got.values())
    return [f"{total} tests ran in {len(names)} packages; Kanban tests: {kanban}",
            "per package: " + ", ".join(f"{n} {got.get(p, [0])[0]}" for n, p in names.items())], errors


def self_test():
    with tempfile.TemporaryDirectory() as t:
        root = pathlib.Path(t)
        for n in ("one", "two"):
            (root / "crates" / n).mkdir(parents=True)
            (root / "crates" / n / "Cargo.toml").write_text(f'[package]\nname = "x-{n}"\n')
        yml = root / "w.yml"

        def run(listed, extra=None, uses=USES):
            yml.write_text("env:\n  SS_CRATES: >-\n    " + listed + "\n" + "\n".join(uses) + "\n")
            return check(root, yml, extra)[1]

        assert run("-p x-one -p x-two", "-p x-two -p x-one") == []
        assert len(run("-p x-one")) == 1 and "crates/two" in run("-p x-one")[0]
        assert len(run("-p x-one -p x-two-more")) == 1, "a longer name must not count"
        assert len(run("-p x-one -p x-two", "-p x-two")) == 1
        assert len(run("-p x-one -p x-two", "")) == 2, "an empty list is a list with nothing in it"
        assert len(run("-p x-one -p x-two", uses=USES[1:])) == 1
        (root / "crates" / "three").mkdir()
        assert run("-p x-one -p x-two") == [], "an empty left-over folder is no crate"
        (root / "crates" / "three" / "lib.rs").write_text("")
        assert len(run("-p x-one -p x-two")) == 1
    head = "     Running unittests src/main.rs (target/debug/deps/{}-0a1b)\n"
    result = "test result: ok. {} passed; 0 failed; 0 ignored; 0 measured\n"
    app = head.format("starsheets") + "".join(f"test home::kanban::t{i} ... ok\n" for i in range(12)) + result.format(12)
    one = head.format("x_one") + result.format(3)
    crate = {"one": "x-one"}
    lines, errors = ran(crate, app + one)
    assert errors == [] and lines[0].startswith("15 tests ran in 2 packages; Kanban tests: 12")
    assert ran(crate, app)[1] == ["no test of x-one ran"]
    assert ran(crate, app + head.format("x_one") + result.format(0))[1] == ["no test of x-one ran"]
    assert len(ran(crate, app.replace("kanban::t1 ", "other::t1 ") + one)[1]) == 1, "11 Kanban tests are too few"
    assert len(ran(crate, "")[1]) == 3, "an empty log is a failure"
    print("check-ci-packages: self-test OK")


args = sys.argv[1:]
if args == ["--self-test"]:
    self_test()
    sys.exit(0)
if args and (len(args) != 2 or args[0] not in ("--list", "--ran")):
    sys.exit(__doc__)
if args and args[0] == "--ran":
    found, errors = crates(ROOT)
    lines, more = ran(found, pathlib.Path(args[1]).read_text(errors="replace"))
    errors += more
else:
    found, errors = check(ROOT, WORKFLOW, args[1] if args else None)
    lines = [f"check-ci-packages: all {len(found)} crates are in the list"]
for e in errors:
    print("FAIL", e)
if errors:
    sys.exit(1)
print("\n".join(lines))
