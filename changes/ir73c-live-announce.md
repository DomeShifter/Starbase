### Changed
- Sheets: IMPORTRANGE now follows changes in the source file. When someone edits a spreadsheet that another open spreadsheet imports from, the importing file reads the changed range again within a few seconds (once per burst of typing, and only the imports whose range the edit touched).
