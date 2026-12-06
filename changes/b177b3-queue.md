### Changed
- At most 2 big moves run at a time on the whole server. A third one now waits its turn: its card says "Waiting to move. 2 big moves run at a time, so it starts by itself when one ends." and can be cancelled. Waiting moves start in the order they were asked for, and a move still waiting when the server restarts starts again by itself instead of failing (card 177, slice 3 of 3).
