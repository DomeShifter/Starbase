### Changed
- Checks (card 352, slice S1b): every workflow now builds with the one Rust version in `rust-toolchain.toml` (1.100.0) and prints it, instead of whatever was newest that day; `scripts/check-rust-version.py` fails when a workflow or the build image names its own. Every pull request checks that the `Cargo.lock` files of Sheets, Docs and Slides are complete (`scripts/check-lock-files.sh`), and all builds and tests use them as they are (`--locked`). A new weekly run (`packages.yml`) checks the three `Cargo.lock` files for packages with a known vulnerability and lists the ones with a newer version; a red run opens an issue. The image the build box compiles in now has a recipe (`docker/build-box/Dockerfile`); no image has been built from it yet. `scripts/check-ci-packages.py` also reports a listed crate that no longer exists, a check that is commented out or followed by `||`, and a failed test in the test log.

Can now: nothing new (structure)
Area: all
