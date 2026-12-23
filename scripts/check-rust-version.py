#!/usr/bin/env python3
"""Fails when a workflow or the build image can use another Rust version than rust-toolchain.toml (card 352).
  check-rust-version.py              check this repository
  check-rust-version.py --self-test  prove that each kind of difference is reported
Fix: in a workflow use `./.github/actions/rust` (or scripts/rust-version.sh for an image tag), never a version or "stable".
"""
import pathlib, re, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
IMAGE = "docker/build-box/Dockerfile"
OURS = pathlib.Path(".github/actions/rust/action.yml")


def check(root):
    m = re.search(r'^channel = "(\d+\.\d+\.\d+)"\r?$', (root / "rust-toolchain.toml").read_text(), re.M)
    if not m:
        return ["rust-toolchain.toml: no line like channel = \"1.2.3\""]
    version, errors = m.group(1), []
    files = sorted((root / ".github" / "workflows").glob("*.y*ml")) + sorted((root / ".github" / "actions").rglob("*.y*ml"))
    if not files:
        errors.append("no workflows found")
    for f in files:
        for n, line in enumerate(f.read_text().splitlines(), 1):
            line = re.sub(r"(^|\s)#.*", "", line)
            if f == root / OURS and '"$version"' in line:
                continue  # installs what scripts/rust-version.sh printed
            if re.search(r"rust-toolchain@|setup-rust-toolchain|rustup (default|toolchain|update|install|run)|RUSTUP_TOOLCHAIN"
                         r"|\b(cargo|rustc) \+|\brust:(?!\$\(\S*scripts/rust-version\.sh\))[\w$]", line):
                errors.append(f"{f.relative_to(root)}:{n}: picks its own Rust version: {line.strip()[:80]}")
    m = re.search(r"^ARG RUST_VERSION=(\S+)$", (root / IMAGE).read_text(), re.M)
    if not m or m.group(1) != version:
        errors.append(f"{IMAGE}: ARG RUST_VERSION is {m.group(1) if m else 'missing'}, rust-toolchain.toml says {version}")
    return errors


def self_test():
    with tempfile.TemporaryDirectory() as t:
        root = pathlib.Path(t)
        (root / ".github" / "workflows").mkdir(parents=True)
        (root / IMAGE).parent.mkdir(parents=True)

        def run(step, image="1.2.3", channel="1.2.3"):
            (root / "rust-toolchain.toml").write_text(f'[toolchain]\nchannel = "{channel}"\n')
            (root / ".github" / "workflows" / "w.yml").write_text(f"steps:\n  {step}\n")
            (root / IMAGE).write_text(f"ARG RUST_VERSION={image}\n")
            return check(root)

        assert run("- uses: ./.github/actions/rust") == []
        assert run("# was dtolnay/rust-toolchain@stable") == [], "a comment runs nothing"
        for bad in ("- uses: dtolnay/rust-toolchain@stable", "- run: rustup default stable", "- run: cargo +nightly build",
                    "- run: docker run library/rust:1.2.3-trixie", "- run: docker run rust:latest", "image: rust:trixie",
                    "- run: docker run rust:$VERSION", "- run: rustup run nightly cargo test", "RUSTUP_TOOLCHAIN: beta"):
            assert len(run(bad)) == 1, bad
        assert run('- run: docker run "library/rust:$(../scripts/rust-version.sh)-trixie" true') == []
        assert len(run("- uses: ./.github/actions/rust", image="1.2.4")) == 1
        (root / OURS).parent.mkdir(parents=True)
        (root / OURS).write_text('run: rustup default "$version"\n')
        assert run("- uses: ./.github/actions/rust") == []
        (root / OURS).write_text("run: rustup default stable\n")
        assert len(run("- uses: ./.github/actions/rust")) == 1, "actions are read too"
        (root / OURS).unlink()
        assert len(run("- uses: ./.github/actions/rust", channel="stable")) == 1
    print("check-rust-version: self-test OK")


if sys.argv[1:] == ["--self-test"]:
    self_test()
elif sys.argv[1:]:
    sys.exit(__doc__)
else:
    problems = check(ROOT)
    for p in problems:
        print("FAIL", p)
    if problems:
        sys.exit(1)
    print("check-rust-version: every workflow and the build image use the version in rust-toolchain.toml")
