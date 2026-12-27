#!/usr/bin/env python3
"""Tests fetch-fonts.py and fetch-dictionary.py against a local stand-in for Google Fonts, GitHub and the package
server that answers 503, cuts files off or damages them. The scripts run as they are, in a folder of their own; only
the host in each address is replaced, and the pauses aren't waited for.
Run: python3 scripts/test-downloads.py   (SCRIPTS=folder tests another copy of the scripts)"""
import hashlib, http.server, json, os, pathlib, re, shutil, struct, subprocess, sys, tempfile, threading, unittest, urllib.parse

SCRIPTS = pathlib.Path(os.environ.get("SCRIPTS") or pathlib.Path(__file__).resolve().parent)
RUN = """
import runpy, sys, time, urllib.request
port, script = sys.argv[1:3]
real = urllib.request.urlopen
def urlopen(req, *a, **k):
    url = req if isinstance(req, str) else req.full_url
    assert url.startswith("https://"), url
    return real(f"http://127.0.0.1:{port}/" + url[8:], *a, **k)
urllib.request.urlopen = urlopen
time.sleep = lambda s: print(f"PAUSE {s}", file=sys.stderr)
sys.path.insert(0, script.rsplit("/", 1)[0])
sys.argv = [script]
runpy.run_path(script, run_name="__main__")
"""
OFL = b"Copyright 2026 The Test Authors\n\nThis Font Software is licensed under the SIL Open Font License, Version 1.1.\n\nSIL OPEN FONT LICENSE Version 1.1\n" + b"words\n" * 200 + b"OTHER DEALINGS IN THE FONT SOFTWARE.\n"
CSS, RAW, CDN = "/fonts.googleapis.com/css2", "/raw.githubusercontent.com/", "/cdn.jsdelivr.net/npm/wordlist-english@1.2.1/"
LICENCE = RAW + "google/fonts/main/ofl/testone/OFL.txt"
STYLES = {"0,400": "regular", "0,700": "bold", "1,400": "italic", "1,700": "bolditalic"}


def font(name):
    tables, body, at = b"", b"", 12 + 32
    for tag, data in ((b"glyf", name.encode() * 100), (b"head", bytes(range(56)))):
        data += bytes(-len(data) % 4)
        summed = data[:8] + bytes(4) + data[12:] if tag == b"head" else data
        tables += struct.pack(">4sLLL", tag, sum(struct.unpack(f">{len(data) // 4}L", summed)) & 0xFFFFFFFF, at + len(body), len(data))
        body += data
    return struct.pack(">LHHHH", 0x10000, 2, 0, 0, 0) + tables + body


def answer(path):
    """What the healthy servers say."""
    where, _, query = path.partition("?")
    if where == CSS:
        family = urllib.parse.parse_qs(query)["family"][0]
        name = "menu" if "text=" in query else STYLES[family.split("@")[1]]
        if name == "bolditalic":
            return 400, b"Missing font family"  # Test One has no such style
        return 200, f"src: url(https://fonts.gstatic.com/{name}.ttf) format('truetype');".encode()
    if where.startswith("/fonts.gstatic.com/"):
        return 200, font(where)
    if where == LICENCE:
        return 200, OFL
    if where.startswith(CDN):
        return 200, b"SCOWL copyright" if where.endswith("Copyright") else json.dumps([where[-14:-5], "word"]).encode()
    return 404, b"404: Not Found"


class Stand(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.seen.append(self.path)
        code, data = answer(self.path)
        length = len(data)
        for part, faults in self.server.faults.items():
            if part in self.path and faults:
                fault = faults[0] if faults[0].startswith("always ") else faults.pop(0)
                fault = fault.removeprefix("always ")
                if fault == "503":
                    code, data = 503, b"Backend.max_conn reached"
                    length = len(data)
                elif fault == "cut":  # the connection breaks halfway
                    data = data[:length // 2]
                elif fault == "half":  # a whole answer that holds half the file
                    data = data[:length // 2]
                    length = len(data)
        self.send_response(code)
        self.send_header("Content-Length", str(length))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *a):
        pass


class Downloads(unittest.TestCase):
    def setUp(self):
        self.dir = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)
        (self.dir / "scripts").mkdir()
        (self.dir / "app").mkdir()
        for name in ("fetch-fonts.py", "fetch-dictionary.py", "download.py"):
            if (SCRIPTS / name).exists():
                shutil.copy(SCRIPTS / name, self.dir / "scripts")
        (self.dir / "app/webfonts.txt").write_text("# a comment\nMenu Name|Test One\n")
        words = {"word"} | {f"-words-{n}" for n in (10, 20, 35, 40, 50, 55, 60, 70)}
        self.words = ("\n".join(sorted(words)) + "\n").encode()
        script = self.dir / "scripts/fetch-dictionary.py"
        text = script.read_text()
        for name, data in (("en-GB.txt", self.words), ("LICENSE.txt", b"SCOWL copyright")):
            text = re.sub(f'"{name}": "[0-9a-f]{{64}}"', f'"{name}": "{hashlib.sha256(data).hexdigest()}"', text)
        script.write_text(text)
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Stand)
        self.server.seen, self.server.faults = [], {}
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.fonts = self.dir / "app/webfonts/menu-name"

    def run_script(self, name="fetch-fonts.py", **faults):
        self.server.seen.clear()
        self.server.faults = faults.get("faults", {})
        r = subprocess.run([sys.executable, "-c", RUN, str(self.server.server_port), str(self.dir / "scripts" / name)],
                           capture_output=True, text=True, timeout=60)
        self.pauses = [int(x) for x in re.findall(r"^PAUSE (\d+)$", r.stderr, re.M)]
        self.last = r.stderr.strip().splitlines()[-1] if r.stderr.strip() else ""
        return r

    def good(self, r):
        self.assertEqual(r.returncode, 0, r.stderr)
        for name in ("regular", "bold", "italic", "menu"):
            self.assertEqual((self.fonts / f"{name}.ttf").read_bytes(), font(f"/fonts.gstatic.com/{name}.ttf"), name)
        self.assertFalse((self.fonts / "bolditalic.ttf").exists())
        self.assertEqual((self.fonts / "LICENSE.txt").read_bytes(), OFL)
        self.assertIn("SIL Open Font License 1.1", (self.dir / "app/webfonts/NOTICE.txt").read_text())

    def refused(self, r, *words):
        self.assertNotEqual(r.returncode, 0, "it said all was well")
        for word in words:
            self.assertIn(word, self.last)
        self.assertNotIn("Traceback", r.stderr)

    def test_all_well(self):
        self.good(self.run_script())
        self.assertEqual(self.pauses, [])

    def test_503_once_then_well(self):
        for part in ("0%2C400", "/bold.ttf", "/menu.ttf", "OFL.txt", "@0,400"):
            with self.subTest(part):
                shutil.rmtree(self.dir / "app/webfonts", ignore_errors=True)
                self.good(self.run_script(faults={part: ["503"]}))

    def test_503_for_longer_than_half_a_minute_then_well(self):
        # 27 December 2026: the licence of one font was refused four times in 30 seconds.
        self.good(self.run_script(faults={"OFL.txt": ["503"] * 5}))
        self.assertEqual(self.pauses, sorted(set(self.pauses)), "the pauses grow")
        self.assertGreater(sum(self.pauses), 120)

    def test_always_503_fails_and_names_the_file(self):
        for part, name in (("@0,700", "menu-name/bold.ttf"), ("/italic.ttf", "menu-name/italic.ttf"),
                           ("text=", "menu-name/menu.ttf"), ("OFL.txt", "menu-name/LICENSE.txt")):
            with self.subTest(name):
                shutil.rmtree(self.dir / "app/webfonts", ignore_errors=True)
                self.refused(self.run_script(faults={part: ["always 503"]}), name, "Test One", "503", "6 tries")

    def test_cut_off_or_half_file_is_fetched_again(self):
        for fault in ("cut", "half"):
            for part in ("/regular.ttf", "/menu.ttf", "OFL.txt"):
                with self.subTest(f"{fault} {part}"):
                    shutil.rmtree(self.dir / "app/webfonts", ignore_errors=True)
                    self.good(self.run_script(faults={part: [fault]}))

    def test_always_cut_off_fails_and_leaves_no_such_file(self):
        for fault in ("always cut", "always half"):
            with self.subTest(fault):
                shutil.rmtree(self.dir / "app/webfonts", ignore_errors=True)
                self.refused(self.run_script(faults={"/regular.ttf": [fault]}), "menu-name/regular.ttf")
                self.assertFalse((self.fonts / "regular.ttf").exists())

    def test_no_licence_anywhere_fails(self):
        (self.dir / "app/webfonts.txt").write_text("Menu Name|Test Two\n")
        for _ in range(2):  # the second time too: nothing remembers that it is missing
            self.refused(self.run_script(), "Menu Name", "no licence")

    def test_what_is_there_is_not_fetched_again(self):
        self.good(self.run_script())
        self.good(self.run_script(faults={"/": ["always 503"]}))
        self.assertEqual(self.server.seen, [])

    def test_only_a_damaged_or_missing_file_is_fetched_again(self):
        self.good(self.run_script())
        (self.fonts / "bold.ttf").write_bytes(font("/fonts.gstatic.com/bold.ttf")[:-9])
        (self.fonts / "LICENSE.txt").unlink()
        self.good(self.run_script())
        self.assertEqual([x.rsplit("/", 1)[1] for x in self.server.seen if "css2" not in x], ["bold.ttf", "OFL.txt"])

    def test_another_family_under_the_same_name_is_fetched(self):
        self.good(self.run_script())
        (self.dir / "app/webfonts.txt").write_text("Menu Name|Test  One\n")
        self.good(self.run_script())
        self.assertIn("/fonts.gstatic.com/regular.ttf", self.server.seen)

    def test_dictionary(self):
        folder = self.dir / "app/dictionary"
        for faults in ({}, {"words-35": ["503"] * 5}, {"british-words-60": ["cut", "half"]}, {"Copyright": ["cut"]}):
            with self.subTest(faults=str(faults)):
                shutil.rmtree(folder, ignore_errors=True)
                r = self.run_script("fetch-dictionary.py", faults=faults)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual((folder / "en-GB.txt").read_bytes(), self.words)
        self.assertEqual(self.run_script("fetch-dictionary.py", faults={"/": ["always 503"]}).returncode, 0)
        self.assertEqual(self.server.seen, [], "it is there already")
        (folder / "en-GB.txt").write_text("cut")
        self.refused(self.run_script("fetch-dictionary.py", faults={"english-words-20": ["always 503"]}), "english-words-20.json", "503")
        # Half a copyright notice is no broken JSON: only the checksum sees it.
        self.refused(self.run_script("fetch-dictionary.py", faults={"Copyright": ["always half"]}), "LICENSE.txt", "checksum")


if __name__ == "__main__":
    unittest.main()
