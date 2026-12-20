### Changed
- Look-alikes: the page's own "what would Keep do" questions (one per group on screen) and the descriptive picture search no longer count as changes on the server, so opening Look-alikes again serves the kept answer instead of working the whole answer out again, and the Drive's remembered file lists and who-may-see-what are no longer thrown away for everyone by them (card 390, slice 4c). Only these two requests are marked, in the server's one route table, each with the reason it writes nothing; every other request but a read still counts as a change, and a test keeps it so. The `lookalikes served` log line now also gives the served answer's age (`age_ms`) and the whole request's time (`total_ms`).

Can now: open Look-alikes a second time without waiting for it to be rebuilt
Area: photos
