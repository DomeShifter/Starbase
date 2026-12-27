#!/usr/bin/env python3
"""Downloads the British English word list Starbase Sheets spell-checks cell text with: SCOWL's word
lists (sizes 10 to 70, the common English words plus the British spellings, with their plurals and
other forms) from the wordlist-english package, into app/dictionary/en-GB.txt (one word per line),
with SCOWL's copyright and permission notice beside it as LICENSE.txt. Run before `trunk build`."""
import json, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from download import get, intact, save, sha256  # noqa: E402

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "app", "dictionary")
BASE = "https://cdn.jsdelivr.net/npm/wordlist-english@1.2.1/"
SIZES = (10, 20, 35, 40, 50, 55, 60, 70)
# A published version of a package never changes, so neither do these files. New BASE or SIZES: run this once, it
# prints the new checksums.
WANT = {
    "en-GB.txt": "58cd09c97fe43774cdfa36350b0f81931e3545cefc88915b3a012f7550d8d95d",
    "LICENSE.txt": "0431713bc793bcaee462a3bf3f1d878cfde1651808863fc6a85dda2a9ea6f189",
}


def main():
    if all(intact(os.path.join(OUT, name), want) for name, want in WANT.items()):
        print("the word list is already there")
        return
    words = set()
    for kind in ("english", "british"):
        for n in SIZES:
            name = f"{kind}-words-{n}.json"
            words.update(json.loads(get(BASE + name, name, json.loads)))
    files = {"en-GB.txt": ("\n".join(sorted(words)) + "\n").encode(), "LICENSE.txt": get(BASE + "Copyright", "Copyright")}
    for name, data in files.items():
        if sha256(data) != WANT[name]:
            sys.exit(f"dictionary/{name} has checksum {sha256(data)}, expected {WANT[name]}")
    for name, data in files.items():
        save(os.path.join(OUT, name), data)
    print(f"{len(words)} words")


if __name__ == "__main__":
    main()
