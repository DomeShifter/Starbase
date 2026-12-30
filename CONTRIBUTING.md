# Contributing to Starbase

Thank you for being here. How to build and change each app: [Starbase Sheets](starsheets/CONTRIBUTING.md),
Starbase Docs and Starbase Slides (the "Building" sections of [README.md](README.md)). This page has
the rules for the whole repository.

## Changelog

Don't edit [CHANGELOG.md](CHANGELOG.md) in a pull request. Add one file instead:
`changes/<branch-or-topic>.md`, with your entries under a heading, written for someone using Starbase:

```markdown
### Added
- Starbase Docs: tables can be sorted by a column (Table › Sort).

### Fixed
- Starbase Sheets: pasting a column of dates no longer shifts them by a day.
```

- Headings: `### Added`, `### Changed`, `### Fixed` (also `### Removed`, `### Security`). Each entry
  starts with `- `; longer entries continue on indented lines.
- One file per pull request (or per topic), named after the branch or topic. Nothing that only
  changes how Starbase is built or tested needs an entry.
- Why: two pull requests that both add a line to CHANGELOG.md conflict with each other; separate
  files never do.

At release time the fragments become the new version's section:
`changes/assemble.py --version X.Y.Z --write` (in the release-preparation pull request) moves them
into `## [X.Y.Z] - <date>` and deletes them; `changes/assemble.py --unreleased` shows what the next
release would say. The release page itself is short: the same pull request adds `docs/releases/X.Y.Z.md`,
written by hand, with what is new for somebody who uses Starbase. The `Release` workflow (`vX.Y.Z` tag) puts
how to update, how to install and a link to CHANGELOG.md at that tag under it. It stops before it pushes an image
when that file is missing, the text is over 100,000 characters, or the changes aren't in CHANGELOG.md yet.

Entries only about the desktop programs wait in `changes/desktop/` while releases are server only
(`assemble.py` reads only the files directly in `changes/`); move them back up for the first
release that ships the desktop programs (`DESKTOP_RELEASE` repository variable, see release.yml).

## Continuous integration

Each app has its own workflow, started only when its folder changes; a newer push to the same
pull request cancels the older run. To keep pull requests quick, some checks run only on `main`
and on release tags, never on pull requests:

| Check | Pull request | `main` and `v*` tags |
|---|---|---|
| Tests, clippy (native and wasm), formatting | yes | yes |
| Web builds | without `wasm-opt` (bigger, same code) | with `wasm-opt` |
| Desktop programs | debug build, starts under a headless X server | release build (ubuntu-22.04), release tests, starts |
| AppImage and Flatpak packages | only when `packaging/**` or their workflow changes | always |
| Windows and macOS builds and tests | only when platform code changes (`starsheets/crates/connect`, `localstore.rs`, `localfile.rs`, `packaging/windows`, `packaging/macos`) or their workflow | always, and weekly |

Build caches are saved only by `main` (GitHub keeps 10 GB per repository; pull-request caches
pushed the main ones out). A pull request starts from `main`'s cache, so its first run is as
quick as later ones. Before pushing, run the formatting, clippy and tests for what you changed
locally: CI confirms, it shouldn't be the place where problems are found.

### The Rust version

`rust-toolchain.toml` is the one place that names the Rust version; every workflow reads it (through
`.github/actions/rust` or `scripts/rust-version.sh`) and prints it in its log. To raise it:

1. Change `channel` in `rust-toolchain.toml` and `ARG RUST_VERSION` in `docker/build-box/Dockerfile`
   (`scripts/check-rust-version.py` fails while they differ).
2. If you build in a container made from that image, build and switch to the new image first:
   otherwise rustup downloads the new version into the running container.
3. Fix what the new clippy and rustfmt report in the same pull request.

The first runs after a change build without a cache. The Flatpak build is the exception: it uses the
Rust that comes with its SDK.

### The lock files

Every build and test uses the versions in `Cargo.lock` exactly (`--locked`), so what is tested is what is
shipped. `scripts/check-lock-files.sh` checks the three files on every pull request, without building. When it
says a file does not match (after a new dependency, a new shared crate or an engine update):

    cd stardocs    # or starsheets, slides
    scripts/fetch-upstream.sh && cargo metadata --format-version 1 > /dev/null

and commit the changed `Cargo.lock`. This adds what is missing and leaves the other versions alone.

### Outdated and unsafe packages

`packages.yml` runs every Monday, and by hand from the Actions tab. It checks the three `Cargo.lock`
files against the RustSec list of known problems and lists the packages that have a newer version; the
result is in the run's summary. A red run means one of two things, and the summary says which: a package has a
known vulnerability that nobody has looked at yet, or a file was **not checked** (the list could not be
downloaded, or a lock file could not be read). A red Monday run opens an issue, or updates the one that is open.

For a known vulnerability: update the package. If that is not possible and the problem cannot reach us, add it
to `scripts/accepted-advisories.toml` with the reason and a date to look at it again; after that date it
is reported again. The check runs on a pull request only when its own files change.
