"""Check the prepared-copy route (cards 30/38, step 3) with real FFmpeg on a running server.
    python3 -I testing/video-playable-check.py --url $URL [--user U --password P]
Needs ffmpeg on the machine running this script (it makes two tiny clips). Uploads an H.264 MKV
(expects mode "repackage") and an MPEG-4 Part 2 AVI (expects "convert"), POSTs
api/files/ID/playable, polls until "ready", then fetches .../playable/raw with a byte range and
checks it is an MP4 ("ftyp" box). Prints one line per clip; exits non-zero on any failure.
No UI: the viewers use this route from step 4 on.
"""
import argparse
import os
import subprocess
import sys
import tempfile
import time
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from seed import Client  # noqa: E402

CLIPS = [
    ("clip.mkv", ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "ac3"], "repackage"),
    ("clip.avi", ["-c:v", "mpeg4", "-c:a", "mp3"], "convert"),
]


def make(path, codec_args):
    src = ["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=3", "-f", "lavfi", "-i", "sine=duration=3"]
    subprocess.run(["ffmpeg", "-v", "error", "-y", *src, *codec_args, "-shortest", path], check=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default=os.environ.get("STARBASE_URL"))
    ap.add_argument("--user", default=os.environ.get("STARBASE_USER", "claude"))
    ap.add_argument("--password", default=os.environ.get("STARBASE_PASSWORD"))
    a = ap.parse_args()
    c = Client(a.url)
    c.call("POST", "api/login", {"username": a.user, "password": a.password})
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, args, want in CLIPS:
            path = os.path.join(tmp, name)
            make(path, args)
            with open(path, "rb") as f:
                fid = c.call("POST", f"api/files?name={name}&as_is=1", f.read(), "application/octet-stream")["id"]
            st = c.call("POST", f"api/files/{fid}/playable")
            mode = st.get("mode")
            for _ in range(300):
                if st.get("state") not in ("working", "busy"):
                    break
                time.sleep(1)
                mode = st.get("mode") or mode
                st = c.call("POST" if st.get("state") == "busy" else "GET", f"api/files/{fid}/playable")
            req = urllib.request.Request(c.base + f"api/files/{fid}/playable/raw", headers={"Range": "bytes=0-15"})
            head = c.op.open(req, timeout=60).read() if st.get("state") == "ready" else b""
            ok = st.get("state") == "ready" and mode == want and head[4:8] == b"ftyp"
            bad += not ok
            print(f"{'OK  ' if ok else 'FAIL'} {name}: state={st.get('state')} mode={mode} (want {want}) mp4={head[4:8] == b'ftyp'}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
