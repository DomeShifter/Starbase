import time, sys
from starbase_browser import session
with session() as s:
    p = s.page
    p.on("console", lambda m: print("CONSOLE", m.type, m.text[:160], flush=True))
    p.on("pageerror", lambda e: print("PAGEERR", str(e)[:200], flush=True))
    for path in ("/docs/", "/"):
        for q in ("?new=1&test", "?new=1"):
            p.goto(s.base + path + q, wait_until="commit")
            for i in range(8):
                time.sleep(4)
                print(path, q, i, p.url[-60:], flush=True)
                if "new=1" not in p.url: break
sys.exit(0)
