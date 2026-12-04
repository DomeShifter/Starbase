#!/usr/bin/env python3
# Last updated: 2026-12-04
"""Timing gate, card 247: page as served vs the same page with the two inline splash scripts removed (old behaviour), same server.
Run: card247_timing.py http://<host>:<port> --browser chromium|firefox. Reports medians of: first-paint, first-contentful-paint (Chromium),
DOMContentLoaded, and the app's first frame (the splash element is removed when the app has started drawing)."""
import os, re, sys, statistics
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

WATCH = """(() => { const t = setInterval(() => { const l = document.querySelector('[id$=_loading]');
  if (l) window.__seen = true; else if (window.__seen) { window.__gone = performance.now(); clearInterval(t); } }, 4); })();"""
JS = """(() => ({fp: (performance.getEntriesByName('first-paint')[0]||{}).startTime ?? -1,
  fcp: (performance.getEntriesByName('first-contentful-paint')[0]||{}).startTime ?? -1,
  dcl: performance.getEntriesByType('navigation')[0].domContentLoadedEventEnd, frame: window.__gone ?? -1}))()"""


def strip(html):  # old behaviour: ONLY the scheme script, the logo/name script and the html.sb-dark CSS removed
    def drop(m):
        t = m.group(0)
        return "" if ("starbase.scheme" in t or "ss_splash_logo" in t) else t
    html = re.sub(r"<script>.*?</script>", drop, html, flags=re.S)
    return re.sub(r"^[^\n]*html\.sb-dark[^\n]*\n", "", html, flags=re.M)


def proxy(upstream, old):
    """Tiny reverse proxy on localhost: same for both variants; the 'old' one strips the new splash bits from the HTML only."""
    import http.server, threading, urllib.request, urllib.error

    class H(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"
        def log_message(self, *a): pass
        def do_GET(self):
            try: r = urllib.request.urlopen(urllib.request.Request(upstream + self.path, headers={"Accept-Encoding": "identity"}), timeout=30); code = r.status
            except urllib.error.HTTPError as e: r = e; code = e.code
            body = r.read(); ct = r.headers.get("content-type", "")
            if old and ct.startswith("text/html"): body = strip(body.decode()).encode()
            self.send_response(code)
            for k, v in r.headers.items():
                if k.lower() in ("content-type", "cache-control", "content-security-policy"): self.send_header(k, v)
            self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{srv.server_port}"


def main():
    a = sys.argv[1:]; remote = "--remote" in a
    a = [x for x in a if x != "--remote"]; base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    if not remote:
        out = os.path.expanduser("~/.cache/starbase-shots/c247t")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card247t", pyname="card247_timing.py", shots_to=out))
    with Session(br, base=base, theme="light") as s:
        browser = s.ctx.browser
        for path in ("/", "/docs/"):
            rows = {"served": [], "old": []}
            urls = {"served": proxy(base, False), "old": proxy(base, True)}
            def run(kind):
                ctx = browser.new_context(color_scheme="dark")
                ctx.add_init_script(WATCH + "try{localStorage.setItem('starbase.scheme','dark')}catch(e){}")
                pg = ctx.new_page(); pg.goto(urls[kind] + path, wait_until="commit")
                try: pg.wait_for_function("window.__gone !== undefined", timeout=25000)
                except Exception: pass
                r = pg.evaluate(JS); ctx.close(); return r
            for kind in ("served", "old"): run(kind)  # warm-up, discarded (same for both)
            for _ in range(10):
                for kind in ("served", "old"):
                    rows[kind].append(run(kind))
            print(f"{br} {path} missing first frame: new {sum(x['frame'] <= 0 for x in rows['served'])}/10, old {sum(x['frame'] <= 0 for x in rows['old'])}/10", flush=True)
            assert any(x["frame"] > 0 for x in rows["old"]), "old variant never starts"
            for k in ("fp", "fcp", "dcl", "frame"):
                f = lambda kind: (round(statistics.median(x[k] for x in rows[kind])), round(min(x[k] for x in rows[kind])), round(max(x[k] for x in rows[kind])))
                n, o = f("served"), f("old")
                print(f"{br} {path} {k}: new {n[0]} ms ({n[1]}-{n[2]}), old {o[0]} ms ({o[1]}-{o[2]}), diff {n[0]-o[0]}", flush=True)


if __name__ == "__main__":
    main()
