### Changed
- Dependabot no longer opens cargo update pull requests for Starbase Sheets. Its Cargo workspace depends on GridCraft sources that are fetched at build time, so Dependabot could not resolve it and every run failed. GridCraft updates are made through the pin file and `pin-engines.sh`.
