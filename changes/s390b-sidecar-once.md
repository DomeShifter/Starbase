### Changed
- Look-alikes: each picture's details file (sidecar) is read once per Look-alikes build, 8 at a time and off the server's request threads, instead of several times per picture one by one (card 390, slice 2). The answer is the same, byte for byte; the `lookalikes stages` log line now also counts the details-file reads and the time spent waiting for the one long date read.
