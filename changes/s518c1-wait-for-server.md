### Fixed
- A page opened while the server is starting, restarting or busy no longer stays blank: Drive, Sheets, Photos and Notes ask again by themselves until the server answers, and say so on the page when it takes longer.
- A public link opened at such a moment no longer says "This link can't be opened": it says "This can't be shown right now. Trying again." and opens the file as soon as the server answers. A link that was turned off or has expired is still told at once.
- Pages that wait like this no longer all ask a restarted server at the same moment.

Can now: open a page or a public link while the server restarts, and it appears by itself
Area: Drive, Sheets, Photos, Notes
