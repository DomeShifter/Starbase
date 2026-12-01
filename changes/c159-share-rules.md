### Sharing: co-editors can share (server rules, card 159 step A0)
- Anyone who can change a file, folder or album may now share it, up to their own access. Only the owner changes the owner, the public link (on/off, password, expiry, downloads) and "remove location when sharing"; viewers and commenters can't share. One rule set (`starbase_design::share_rule`) used by the apps and the server.
- Sharing saves are per person: only the people sent change; everyone else keeps their place. The old whole-list save still works, and owner-only settings sent back unchanged are accepted.
- A deleted account still on a share list no longer blocks the save: it is left out and named in the reply (`skipped`, `note`).
- Albums: "Can add photos" members may share up to "Can add photos"; album sharing also takes a per-person diff (`{"people": {...}}`).
