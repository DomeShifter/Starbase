### Changed
- Server structure (card 336, slice S5): the server's access check now refuses any request it has no rule for, instead of passing it on, and it ignores values that only the server itself may set. A new kind of request without a rule stops the build. Tests: the list of who may do what is compared with the server's own list of endpoints. Nothing changes for people.

Can now: nothing new (structure)
Area: server
