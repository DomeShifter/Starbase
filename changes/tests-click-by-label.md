### Changed
- Test tooling: in test mode the test hook now lists every clickable control by its visible label (from the accessibility tree), so browser checks can click any button or link without it registering a test name. Registered names still win; a label several controls share is refused and listed with every spot.
