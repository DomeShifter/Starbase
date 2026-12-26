### Fixed
- Sheets: Replace and Replace all in Find and replace no longer change more than you can see. They wrote back what a cell showed: 3.14159 shown as 3.14 became 4.14, and the text 0012 became the number 13. Cells on hidden sheets and in hidden rows were changed without a word, and a misspelt sheet name in "Specific range" changed the sheet on screen. Now rounded numbers, dates, amounts with a currency sign or %, formulas you didn't ask to search in, and hidden or protected cells are left alone. A text like 0012 stays text, and a range that isn't there says "Not a valid range".
- Sheets: Replace all says how many cells it changed, how many it left alone and why. The window also says when Undo can't bring everything back and when others have the file open.

Can now: trust that Replace in Sheets changes only what you see, and read which cells it left alone and why
Area: Sheets
