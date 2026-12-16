### Changed
- Server: the device, single sign-on and live-update connections work out who is asking once per request; any write is checked again after its body arrives, so a person removed or signed out during an avatar upload or a small save is refused and nothing is written (card 334).
