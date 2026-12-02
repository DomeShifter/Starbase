"""Card 170 mockup-gate C, frames 12 and 14 (verify helper runs this; build helper did not).

Checks, Chromium + Firefox, 1280x800 and 960x720:
1. Drive, a server (added) folder that does not answer: use card170_shots.py frame 12's route
   (adds ada/starbase-mounts/Music to the Drive list and aborts its folder read). Open Music.
   - test hook `empty` == "unreachable"; target `drive:unreachable` shows "Can't reach this folder"
     and "The disk or network share that holds Music isn't answering. Your files are not lost."
   - header: crumbs "My files ›", title "Music"; no count line, no switch, no Share
     (`head_shown.count` null, no `drive:scope:this` target).
   - stop aborting the route, click `drive:unreachable:retry` (Try again): the folder reads again
     and its files show (`empty` null). Abort again + click the Music menu row: same page back.
   - a typed address of a folder that does not exist (#/files/ada/nope) still says
     "This folder doesn't exist or was moved" (`empty` == "missing").
2. Photos, held loading: card170_shots.py frame 14's route (hold every api/photos read), switch
   to Photos. `photos.skeleton` true, target `photos:loading-tiles` covers the grid area with grey
   tiles (rows ~140 px tall at 1280, five tiles per row), no "Loading…" text anywhere. Release
   the route: tiles go, pictures show (`photos.skeleton` false). Also click, type and wheel-scroll
   the main area while tiles show: nothing breaks.
"""
import sys
sys.exit("not written to run yet: follow the steps above with starbase_ui (verify helper)")
