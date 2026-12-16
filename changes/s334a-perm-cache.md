### Changed
- Clicks are quicker for everyone (card 334, slice 1): opening a file, starring it, folder colours and similar personal settings no longer make the server work out everyone's permissions again, and the account list is kept in memory instead of being read from disk several times per click. Any change to accounts, shares or permission settings still counts on the very next request.
