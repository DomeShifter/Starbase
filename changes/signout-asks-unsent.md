### Changed
- Docs: when you sign out, in any app, while a document has changes in this browser that weren't sent, Starbase asks: "Stay and send it" or "Sign out and delete it here". Where nothing can be sent, the first button says only "Stay". It names the documents. Nothing is deleted until the server has signed you out. If that takes too long, what is kept in this browser stays here. After that, a tab that is still open keeps nothing here any more until it has saved again. The question is about what is kept in this browser: words that are only in another open tab stay in that tab, are sent only as its own person, and that tab says that it is signed out.

### Fixed
- A Wi-Fi's own sign-in page no longer counts as the server's answer when you sign out.
- Sign out on a page that belongs to somebody else no longer signs out the person who is signed in now. The next try first asks the server who is signed in; without an answer nothing opens and nothing is deleted.

Can now: choose what happens to unsent changes when you sign out
Area: Docs
