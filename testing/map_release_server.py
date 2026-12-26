#!/usr/bin/env python3
"""Card 45: a release server of our own for the checks of "Map detail": nothing is ever downloaded from the internet.
Run on the test server's machine:  python3 -I testing/map_release_server.py DIR PORT
DIR holds the map files that starsheets/map/maps.json lists; asked for as /<release>/<file>, with ranges.
/ctl?rate=BYTES_PER_SECOND (0 = as fast as it goes), /ctl?down=1 (every request fails) and /ctl?down=0 change how it
answers; every answer of /ctl is the number of requests so far. The server program must be a debug build with
STARBASE_CHECK_MAP_RELEASES=http://<this machine>:PORT."""
import http.server, os, re, sys, time, urllib.parse

HOW = {"rate": 0, "down": 0}
ASKED = [0]


class Answer(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def say(self, code, body=b""):
        self.send_response(code)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path, _, query = self.path.partition("?")
        if path == "/ctl":
            for k, v in urllib.parse.parse_qsl(query):
                if k in HOW:
                    HOW[k] = int(v)
            return self.say(200, str(ASKED[0]).encode())
        ASKED[0] += 1
        name = os.path.basename(path)
        file = os.path.join(sys.argv[1], name)
        if HOW["down"]:
            return self.say(503)
        if not re.fullmatch(r"/map-[0-9-]+/world-[0-9a-f-]+\.pmtiles", path) or not os.path.isfile(file):
            return self.say(404)
        size = os.path.getsize(file)
        m = re.fullmatch(r"bytes=(\d+)-(\d+)", self.headers.get("Range", ""))
        a, b = (int(m[1]), min(int(m[2]), size - 1)) if m else (0, size - 1)
        if a > b:
            return self.say(416)
        self.send_response(206 if m else 200)
        self.send_header("Content-Length", str(b - a + 1))
        if m:
            self.send_header("Content-Range", f"bytes {a}-{b}/{size}")
        self.end_headers()
        with open(file, "rb") as f:
            f.seek(a)
            left = b - a + 1
            while left:
                piece = f.read(min(left, 1 << 18))
                try:
                    self.wfile.write(piece)
                except OSError:
                    self.close_connection = True
                    return
                left -= len(piece)
                if HOW["rate"]:
                    time.sleep(len(piece) / HOW["rate"])


http.server.ThreadingHTTPServer(("", int(sys.argv[2])), Answer).serve_forever()
