#!/usr/bin/env python3
"""Checks the packages in our three Cargo.lock files against the RustSec list of known problems, with cargo-audit (card 352).
  check-packages.py              all three files
  check-packages.py --self-test  the rules below, on recorded output
  check-packages.py --known-bad  cargo-audit itself must report a lock file with a known-bad package
Exit 0: nothing new. 1: a known vulnerability that is not in scripts/accepted-advisories.toml, or whose look_again date has
passed. 3: a file was NOT CHECKED (this wins over 1), or the accepted list is wrong.
Unmaintained and withdrawn packages are in the output but fail nothing. Needs cargo-audit on the PATH.
In a workflow the result also goes into the run's summary (GITHUB_STEP_SUMMARY); --report FILE writes it to a file too.
"""
import datetime, os, pathlib, re, subprocess, sys, tempfile, tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
ACCEPTED = ROOT / "scripts" / "accepted-advisories.toml"
LOCKS = ["starsheets/Cargo.lock", "stardocs/Cargo.lock", "slides/Cargo.lock"]


def accepted(text):
    """{(id, package, version): (reason, look_again)}; raises ValueError on an entry without a reason or a date."""
    out = {}
    for e in tomllib.loads(text).get("accepted", []):
        if not all(isinstance(e.get(k), str) and e[k].strip() for k in ("id", "package", "version", "reason")) \
                or type(e.get("look_again")) is not datetime.date:
            raise ValueError(f"accepted-advisories.toml: an entry needs id, package, version, reason and look_again (a date): {e}")
        out[e["id"], e["package"], e["version"]] = e["reason"], e["look_again"]
    return out


def found(lock, rc, out):
    """[(id, package, version, title)] from cargo-audit's output, or None when it did not scan the file or we cannot read the result."""
    if rc not in (0, 1) or f"Scanning {lock} for vulnerabilities" not in out:
        return None
    hits = []
    for block in re.split(r"^(?=Crate: )", out, flags=re.M)[1:]:
        f = dict(re.findall(r"^(Crate|Version|Warning|Title|ID): +(.*\S)", block, re.M))
        if "Warning" not in f:
            if not {"Crate", "Version", "ID"} <= f.keys():
                return None
            hits.append((f["ID"], f["Crate"], f["Version"], f.get("Title", "")))
    total = re.search(r"^error: (\d+) vulnerabilit(?:y|ies) found", out, re.M)
    if len(hits) != (int(total.group(1)) if total else 0) or bool(hits) != (rc == 1):
        return None
    return hits


def judge(lock, rc, out, ok, today):
    """(exit code, report lines, the accepted entries this file uses)."""
    hits = found(lock, rc, out)
    if hits is None:
        return 3, [f"- **{lock}**: NOT CHECKED (cargo-audit exit {rc}): " + " ".join(out.split())[-300:]], set()
    new, used = [], set()
    for hit in hits:
        entry = ok.get(hit[:3])
        if entry:
            used.add(hit[:3])
        if not entry or entry[1] < today:
            why = f" (accepted until {entry[1]}: look again)" if entry else ""
            new.append(f"  - {hit[1]} {hit[2]}, [{hit[0]}](https://rustsec.org/advisories/{hit[0]}): {hit[3]}{why}")
    head = f"- **{lock}**: {len(new)} to look at, {len(hits) - len(new)} accepted"
    return (1 if new else 0), [head, *new], used


def audit(lock, cwd):
    p = subprocess.run(["cargo-audit", "audit", "--color", "never", "--file", lock], cwd=cwd,
                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    return p.returncode, p.stdout


def worst(codes):
    return 3 if 3 in codes else max(codes)


def main(report):
    try:
        ok = accepted(ACCEPTED.read_text())
    except (OSError, ValueError) as e:
        codes, lines, unused = [3], [f"- NOT CHECKED: {e}"], []
    else:
        codes, lines, seen = [], [], set()
        for lock in LOCKS:
            rc, out = audit(lock, ROOT)
            print(f"=== {lock}\n{out}")
            code, more, used = judge(lock, rc, out, ok, datetime.date.today())
            codes.append(code)
            lines += more
            seen |= used
        unused = [] if 3 in codes else [f"- No longer needed in accepted-advisories.toml: {' '.join(k)}" for k in ok if k not in seen]
    text = "\n".join(["## Known problems in our packages", "", *lines, *unused]) + "\n"
    print(text)
    for f in (os.environ.get("GITHUB_STEP_SUMMARY"), report):
        if f:
            with open(f, "a") as o:
                o.write(text)
    return worst(codes)


def known_bad():
    with tempfile.TemporaryDirectory() as t:
        pathlib.Path(t, "Cargo.lock").write_text('version = 4\n\n[[package]]\nname = "smallvec"\nversion = "1.6.0"\n'
                                                 'source = "registry+https://github.com/rust-lang/crates.io-index"\n')
        rc, out = audit("Cargo.lock", t)
        hits = found("Cargo.lock", rc, out)
    if not hits or ("RUSTSEC-2021-0003", "smallvec", "1.6.0") not in [h[:3] for h in hits]:
        sys.exit(f"{out}\ncheck-packages: smallvec 1.6.0 has RUSTSEC-2021-0003 and was not reported (exit {rc})")
    print("check-packages: the known-bad package (smallvec 1.6.0) is reported")


def self_test():
    # Recorded from cargo-audit 0.23.0 on 2026-12-22, shortened.
    scan = "    Fetching advisory database\n    Scanning a/Cargo.lock for vulnerabilities (9 crate dependencies)\n"
    hit = "Crate:     {}\nVersion:   {}\nTitle:     Some title\nDate:      2023-11-22\nID:        {}\nSolution:  Upgrade\n\n"
    rsa, zip3 = hit.format("rsa", "0.9.10", "RUSTSEC-2023-0071"), hit.format("zip", "3.0.0", "RUSTSEC-2026-0369")
    warned = "Crate:     chrono\nVersion:   0.4.45\nWarning:   unmaintained\nTitle:     x\nID:        RUSTSEC-2026-0543\n\n"
    entry = '[[accepted]]\nid = "RUSTSEC-2023-0071"\npackage = "rsa"\nversion = "0.9.10"\nreason = "r"\nlook_again = 2027-03-22\n'
    ok, day = accepted(entry), datetime.date(2027, 3, 22)

    def code(rc, out, ok=ok, today=day):
        return judge("a/Cargo.lock", rc, out, ok, today)[0]

    one = "error: 1 vulnerability found!\n"
    assert code(0, scan) == 0 and code(0, scan + warned + "warning: 1 allowed warning found\n") == 0
    assert code(1, scan + rsa + warned + one) == 0, "accepted"
    assert code(1, scan + rsa + one, today=day + datetime.timedelta(1)) == 1, "the date has passed"
    assert code(1, scan + rsa.replace("0.9.10", "0.9.9") + one) == 1, "another version is not accepted"
    assert code(1, scan + rsa + zip3 + "error: 2 vulnerabilities found!\n") == 1, "a new one beside an accepted one"
    assert "zip 3.0.0" in "\n".join(judge("a/Cargo.lock", 1, scan + zip3 + one, ok, day)[1])
    # Not checked: the lock file or the list could not be read, or the output is not what we know.
    assert code(2, "error: not found: Couldn't load a/Cargo.lock\n") == 3
    assert code(1, "error: couldn't fetch advisory database\n") == 3
    assert code(0, "") == 3 and code(1, scan) == 3 and code(0, scan + rsa + one) == 3
    assert code(1, scan + rsa + "error: 2 vulnerabilities found!\n") == 3, "one could not be read"
    assert worst([0, 1, 0]) == 1 and worst([1, 3, 0]) == 3 and worst([0, 0]) == 0
    for bad in (entry.replace('"r"', '""'), entry.replace("look_again = 2027-03-22\n", ""), entry.replace("2027-03-22", '"soon"')):
        try:
            accepted(bad)
        except ValueError:
            continue
        raise AssertionError(f"taken as good: {bad}")
    accepted(ACCEPTED.read_text())
    print("check-packages: self-test OK")


args = sys.argv[1:]
if args == ["--self-test"]:
    self_test()
elif args == ["--known-bad"]:
    known_bad()
elif not args or (len(args) == 2 and args[0] == "--report"):
    sys.exit(main(args[1] if args else None))
else:
    print(__doc__)
    sys.exit(2)
