"""Downloads for the build (fetch-fonts.py, fetch-dictionary.py). A fault at a server is tried again with growing
pauses; an answer that is cut off or damaged counts as a fault too. After the last try the build stops with a sentence
naming the file: nothing missing or damaged is ever left out in silence. Tests: scripts/test-downloads.py."""
import hashlib, http.client, os, sys, time, urllib.error, urllib.parse, urllib.request

# Seconds between the tries. 2026-12-27: GitHub's file server answered 503 on and off for four minutes, and one
# licence was still refused after the 30 seconds we waited then.
PAUSES = (5, 10, 20, 40, 60)
UA = "Mozilla/5.0"  # without a modern browser's user agent Google's CSS API answers with TTF links


def get(url, what, check=None, absent=()):
    """The bytes at url, or None when the server answers with a status in `absent` ("there is no such file").
    `check(bytes)` raises ValueError when they are damaged. `what` names the file in messages."""
    host = urllib.parse.urlsplit(url).hostname
    for pause in (*PAUSES, None):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": UA}), timeout=30) as r:
                data = r.read()
            if check:
                check(data)
            return data
        except urllib.error.HTTPError as e:
            if e.code in absent:
                return None
            why, again = f"HTTP {e.code} {e.reason}", e.code >= 500 or e.code in (408, 429)
        except (OSError, http.client.HTTPException, ValueError) as e:
            why, again = f"{type(e).__name__}: {e}", True
        if not again or pause is None:
            tries = f"{len(PAUSES) + 1} tries" if again else "1 try"
            sys.exit(f"{what} could not be downloaded from {host} ({tries}): {why}")
        print(f"{what}: {host}: {why}; trying again in {pause} s", file=sys.stderr)
        time.sleep(pause)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def intact(path, want):
    """Is the file there, with this checksum?"""
    try:
        with open(path, "rb") as f:
            return sha256(f.read()) == want
    except OSError:
        return False


def save(path, data):
    """Whole or not at all: a build that is stopped halfway leaves no half file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path + ".part", "wb") as f:
        f.write(data)
    os.replace(path + ".part", path)
