### Fixed
- Kanban (card 508): a due date typed without a year now means the nearest one to today, not this year's. "5 Jan" typed in December is next January, and an overdue "28 Dec" still shows as overdue after New Year, with its year.
- Docker Compose guide: it now also makes and hands over the `photos-cache` folder, so Photos starts. When Photos can't write its cache folder, the owner's message now says so and who must own the folder (everyone else keeps the short sentence).
- Privacy page: now lists every outside connection the server can make (face and AI model downloads, map tiles, the grammar service that receives the text being checked) and says what IMPORTRANGE does. SECURITY.md no longer says Starbase has no sign-in. The changelog has its 0.4.0 section.

Can now: read the privacy page as the full list of outside connections, and type a due date such as "5 Jan" in December and get the right year.
Area: kanban
