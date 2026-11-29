"""Check the prepared-copy route (cards 30/38, step 3) with real FFmpeg on a running server.
    python3 -I testing/video-playable-check.py --url $URL [--user U --password P]
Needs ffmpeg on the machine running this script (it makes two clips) and the server needs ffmpeg too.
Uploads an H.264 MKV (mode "repackage") and a longer MPEG-4 Part 2 AVI (mode "convert", seen while
working), POSTs api/files/ID/playable, polls until "ready", then fetches .../playable/raw with byte
ranges (start, and a seek into the middle: expects 206 and the right length). Also checks: a text
file is refused (415), a second video while one converts says "busy", and with --other-user a second
user without access gets 403. Prints one line per check; exits non-zero on any failure.
No UI: the viewers use this route from step 4 on.
"""
import argparse
import os
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from seed import Client  # noqa: E402

CLIPS = [
    ("clip.mkv", ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "ac3"], "repackage", 3, "320x240"),
    ("clip.avi", ["-c:v", "mpeg4", "-c:a", "mp3"], "convert", 240, "1280x720"),
]


def make(path, codec_args, secs=3, size="320x240"):
    src = ["-f", "lavfi", "-i", f"testsrc=size={size}:rate=25:duration={secs}", "-f", "lavfi", "-i", f"sine=duration={secs}"]
    subprocess.run(["ffmpeg", "-v", "error", "-y", *src, *codec_args, "-shortest", path], check=True)


def http(c, method, path, headers=None, data=None):
    """Status, body and headers without exiting on an HTTP error."""
    req = urllib.request.Request(c.base + path, data=data, method=method, headers=headers or {})
    try:
        with c.op.open(req, timeout=60) as r:
            return r.status, r.read(), r.headers
    except urllib.error.HTTPError as e:
        return e.code, e.read(), e.headers


def upload(c, name, data):
    return c.call("POST", f"api/files?name={name}&as_is=1", data, "application/octet-stream")["id"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default=os.environ.get("STARBASE_URL"))
    ap.add_argument("--user", default=os.environ.get("STARBASE_USER", "claude"))
    ap.add_argument("--password", default=os.environ.get("STARBASE_PASSWORD"))
    ap.add_argument("--other-user")
    ap.add_argument("--other-password")
    a = ap.parse_args()
    c = Client(a.url)
    c.call("POST", "api/login", {"username": a.user, "password": a.password})
    bad = 0

    def report(ok, text):
        nonlocal bad
        bad += not ok
        print(f"{'OK  ' if ok else 'FAIL'} {text}")

    with tempfile.TemporaryDirectory() as tmp:
        ids = {}
        for name, args, want, secs, size in CLIPS:
            path = os.path.join(tmp, name)
            make(path, args, secs, size)
            with open(path, "rb") as f:
                ids[name] = upload(c, name, f.read())
        fid = ids["clip.mkv"]
        st = c.call("POST", f"api/files/{fid}/playable")
        for _ in range(60):
            if st.get("state") not in ("working", "busy"):
                break
            time.sleep(1)
            st = c.call("GET", f"api/files/{fid}/playable")
        code, body, hd = http(c, "GET", f"api/files/{fid}/playable/raw", {"Range": "bytes=0-15"})
        report(st.get("state") == "ready" and code == 206 and body[4:8] == b"ftyp", f"clip.mkv repackage: state={st.get('state')} range0={code} mp4={body[4:8] == b'ftyp'}")
        total = int(hd.get("Content-Range", "/0").split("/")[1])
        code, body, hd = http(c, "GET", f"api/files/{fid}/playable/raw", {"Range": f"bytes={total // 2}-{total // 2 + 99}"})
        report(code == 206 and len(body) == 100 and hd.get("Content-Range", "").startswith(f"bytes {total // 2}-"), f"seek into middle: {code} len={len(body)} {hd.get('Content-Range')}")

        # non-video refused
        tid = upload(c, "note.txt", b"hello")
        code, _, _ = http(c, "POST", f"api/files/{tid}/playable")
        report(code == 415, f"text file refused: {code}")

        # convert, with a second request meanwhile
        cid = ids["clip.avi"]
        st = c.call("POST", f"api/files/{cid}/playable")
        # the second video is a copy under another name (same content), so it is a different file
        other = upload(c, "second.avi", open(os.path.join(tmp, "clip.avi"), "rb").read())
        busy = c.call("POST", f"api/files/{other}/playable").get("state")
        report(busy == "busy", f"second request while one runs: {busy}")
        modes, t0 = set(), time.time()
        while st.get("state") in ("working", "busy") and time.time() - t0 < 600:
            time.sleep(1)
            st = c.call("GET", f"api/files/{cid}/playable")
            if st.get("mode"):
                modes.add(st["mode"])
        print(f"     convert took {time.time() - t0:.0f}s, modes seen {modes}")
        code, body, _ = http(c, "GET", f"api/files/{cid}/playable/raw", {"Range": "bytes=0-15"})
        report(st.get("state") == "ready" and "convert" in modes and body[4:8] == b"ftyp", f"clip.avi convert: state={st.get('state')} range0={code}")

        if a.other_user:
            o = Client(a.url)
            o.call("POST", "api/login", {"username": a.other_user, "password": a.other_password})
            codes = [http(o, "POST", f"api/files/{fid}/playable")[0], http(o, "GET", f"api/files/{fid}/playable/raw")[0]]
            report(codes == [403, 403], f"viewer without access: {codes}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
