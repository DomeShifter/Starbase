### Fixed
- Card 340 S2d (follow-up of S2c): a .doc or .rtf open in Docs is never written. Its first Save asks the server for a new .docx (one ending, never "Letter.rtf.xlsx"), beside the original when you may add files there, else in your own folder; the folder icon before that save only picks where it goes; renaming in the title row before it sets its name; the server refuses an app save over a .doc/.rtf (the Drive's deliberate "upload a new version" still works, but not with a .docx: that would leave a .docx inside a file called .rtf).
- A save refused because its folder is being moved is no longer taken for "someone else changed it": the text is kept, the reason shows and it saves by itself afterwards (.doc, .rtf and .docx; a commenter's comments too).

Can now: rename or pick the folder of a .doc or .rtf's .docx copy before its first save, and save one shared with you for editing
Area: docs
