# Big-library bench (card 190)

Times the main server jobs against a fake library the size of a real one, so slowness is measured
instead of guessed, and a later change that brings it back is caught. It is heavy, so it runs on
demand on the build box, never in GitHub CI and never against a production server.

## Pieces

| File | Job |
|---|---|
| `genlib.py` | builds the fake library on the bench share (a CIFS network share, like production) |
| `bench.py` | times a test server that has the library mounted; one line per measure |
| `budgets.json` | the stored baseline per size, box and measure (median, date, commit) |
| `run-bench.sh` | the wrapper: `gen` builds the library, `run` starts a test server, runs the bench, stops it |
| `test_bench.py` | tests of the bench itself (guards, 30% rule, 0-item rule, generator rerun) |

## The library

`run-bench.sh gen 18k` builds the shape of a real 18k library: 18,413 pictures (300 of them
12-megapixel, the rest about 5 KB) and 697 short videos in 199 year/month folders, half the
pictures with GPS, about 3% with an XMP sidecar, about 2% of videos without a date. Every file has
unique bytes (Photos skips identical files) and a taken date inside its folder's month. A rerun
writes nothing new; `manifest.json` in the library holds the counts and a checksum. Sizes 50k and
100k exist in the generator but are a later step (disk budget on the 10 GB share).

The generator refuses any target that is not inside the bench share, or a bench share that is not
a network (CIFS) mount. It refuses to start when the build box has under 10% disk free.

## A run

`run-bench.sh run 18k` claims a test server slot, starts the server with the library mounted as the
`bench` account's `Pictures` folder, and runs `bench.py` there (memory-capped, idle disk priority).
`bench.py` refuses any server that is not a local test container with the bench library mounted.
It creates two accounts: `bench` owns the library, `bench2` has no shares and must see none of it.

A full 18k run takes hours (the first Photos index is the long part), so start it detached:
`run-bench.sh start 18k --accept` returns at once and keeps running after the session ends; `bench.py`
runs on the build box as its own systemd service, and its progress lines (pictures/minute every minute,
one line per finished measure) go to `~/.cache/starbase/jobs/bench-18k.log` (or `$BENCH_LOG`).
Waits never use a fixed time limit: one fails only after 10 minutes with no progress (`--stall`),
where progress = the count moved or the server is still using CPU. Each finished measure is saved to
`result.json` straight away, so a later failure keeps the earlier numbers.

| Row | Measure | Runs |
|---|---|---|
| B1 | Drive whole-tree index, first call (cold) and warm | 1 + 5 |
| B25 | Photos index from empty (Photos turned on for the library) until nothing is waiting | 1 |
| B5 | Drive list: account root, one month folder | 5 |
| B12 | first Photos page (`all=1`): time, bytes raw and on the wire (gzip) | 5 |
| B22 | full rescan ("Scan now") until idle | 3 |
| B7 | server memory after indexing and its peak | 1 |
| B30 | one thumbnail already made (40 of them, each alone): median and p95 | 40 |
| B31 | a file save while 40 thumbnails load at once (card 187's "Doc save" target: under 100 ms) | 5 |
| B32 | Drive whole-tree list with the short list cache bypassed | 5 |
| B33 | server memory with the file id maps loaded (card 187) | 1 |

Each timing is the median of its runs. A row FAILS when the median is more than 30% worse than
the baseline for the same size and box, or when it compared 0 items (or fewer than the library
holds): an empty list proves nothing. The other rows of the card's list (thumbnails, Doc save while
thumbnailing, Bin 5,000 + Undo, backup, per-step `all=1` server timings) come in later steps.

## Accepting a new baseline

Only after a deliberate change: `run-bench.sh run 18k --accept` stores this run's medians in
`budgets.json`; commit it with the reason in the commit message.

## Tests of the bench

    python3 -I testing/bench/test_bench.py      # needs Pillow and ffmpeg
