### Fixed
- Drive: Delete, Delete forever and Empty Bin still work when the server's disk is full, so you can make room again, and signing in works with a full disk. For this the server keeps 32 MB aside among its own settings, which only these may use. It sets that room aside when it starts, or within the hour, once 128 MB is free: a server that has less free when it gets this version can't do this yet, and says so once in its log.

Can now: empty the Bin on a server with a full disk
Area: Drive
