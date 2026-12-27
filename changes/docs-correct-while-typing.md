### Added
- Docs: Settings > Docs > Editing > Correct while I type. One switch for everything Docs corrects as you type, and a tick with an example for each kind: curly quotes, capitals, words and signs, dashes, fractions, web addresses, lists, and more under More corrections. Your choice is on your account, so it is the same on every computer.
- Docs: Tools > AutoCorrect goes straight there.

### Changed
- Docs: Undo right after a curly quote gives back the straight one, and Undo right after a word that Enter corrected gives back what you typed and leaves the new line.
- Docs no longer learns from Undo in secret: taking back one capital after "there." used to stop every later capital after that word. Words with two capitals in My dictionary, such as CTs, stay as they are.
- Docs: no capital after al., ed., eds. and prof., and degrees such as MSc, BSc and MPhil stay as you type them.
- Docs: take an automatic capital away with Backspace and type the word small, and it stays small.
- Docs: the switches in the old AutoCorrect window, which were kept in one browser only, are gone. Your own abbreviations stay, still in this browser only, and are behind the button Open.

### Fixed
- Docs: while Suggesting, a correction no longer changes or removes words that were there already without marking them.
- Docs: while Suggesting, a dash made from hyphens typed against existing text is now part of the suggestion, so refusing it takes the dash away too.
- Docs: typing on no longer turns two hyphens further back in the paragraph ("foo--bar") into a dash. Only those in the word you just typed become one, so after Undo they stay two hyphens.
- Docs: corrections leave web addresses, e-mail addresses and linked words alone. "https://a.org/foo--bar" could get a dash in it and then lead to another page, and a space typed right behind an existing link could change where that link goes.
- Docs: after Undo gave the hyphen of "red - blue" back, a second space no longer makes it a dash again.

Can now: choose for yourself what Docs changes while you type, on every computer at once.
Area: docs
