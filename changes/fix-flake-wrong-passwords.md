### Fixed
- Server tests: the "too many wrong passwords" test no longer fails now and then (a 429 where it expected 401). It counted wrong tries on the name "boss", which other tests also use; it now uses a name of its own, and a new check fails any test that counts tries up to the limit without one. The limit itself is unchanged.

Can now: nothing new (structure)
Area: server
