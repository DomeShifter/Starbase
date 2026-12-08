import time, sys
from starbase_browser import session
with session() as s:
    p = s.page
    p.on("framenavigated", lambda f: print("NAV", f.url[-70:], flush=True) if f == p.main_frame else None)
    p.on("pageerror", lambda e: print("PAGEERR", str(e)[:300], flush=True))
    p.on("console", lambda m: print("CONSOLE", m.type, m.text[:200], flush=True) if m.type in ("error", "panic") or "panick" in m.text.lower() or "redirect" in m.text.lower() else None)
    p.on("response", lambda r: print("RESP", r.status, r.url[-70:], flush=True) if r.status >= 400 else None)
    for path in ("/docs/", "/"):
        p.goto(s.base + path + "?new=1", wait_until="commit")
        time.sleep(25)
        print(path, "FINAL", p.url[-60:], "hist", p.evaluate("history.length"), flush=True)
sys.exit(0)
