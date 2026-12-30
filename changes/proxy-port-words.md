### Fixed
- Behind a proxy on another port (such as `https://name:8443`), sign-in was refused as "from another web site". The message now says what to do: set `STARBASE_PUBLIC_URL` to that address, with its port. The install guide says so too.
- Photos: the log of a new, empty data folder no longer has a line that reads like a fault ("decisions not moved").

Can now: Use Starbase behind a proxy on any port, and be told which setting is missing when sign-in is refused.
Area: Drive, Photos
