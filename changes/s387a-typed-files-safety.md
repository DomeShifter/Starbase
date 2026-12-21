Server structure (card 387, follow-up to card 347): no visible change. The shared file-list reply type can now only be read, never written (so it can't put empty values on the wire), and a new check at the real `/api/files` address compares a list with a star, a folder colour and folder facts byte for byte with a stored reply.

Can now: nothing new (structure)
Area: server
