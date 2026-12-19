### Changed
- Sheets keep each row's cells as a sorted list instead of one tree node per cell. Files, saves and copies are byte for byte the same; the spreadsheet engine now needs about 1 MB less memory while opening the large test sheet (393 MB to 391 MB requested).
