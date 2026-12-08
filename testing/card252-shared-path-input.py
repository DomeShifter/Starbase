import os, sys, json, time, urllib.parse
from starbase_browser import unique_name
import starbase_ui
SECRET = "ZZPRIVATEPARENT"
SIBLING = "ZZSIBLINGMARK"  # a folder BESIDE the secret one (review round 5)
J = {"content-type": "application/json"}
enc = urllib.parse.quote
tag = unique_name("zz")
with starbase_ui.Session("chromium" if os.environ.get("SBK_BROWSER", "chromium") != "firefox" else "firefox", base=os.environ["SBK_BASE"], theme="dark", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    u.sign_in("ada")
    api = u.ctx.request; base = u.base
    def post(path, data=None, body=None):
        r = api.post(base + path, headers=J if data is not None else {}, data=json.dumps(data) if data is not None else body)
        assert r.status < 300, (path, r.status, r.text()[:200]); return r
    bob = "bob" + tag.replace("-", "")[-6:]
    post("/api/users", {"username": bob, "name": "Bob", "password": bob + "password1"})
    top = f"{SECRET}"; mine = f"ada/{top}/{tag}"; inner = f"{mine}/Inner"
    post(f"/api/folders?path=ada&name={enc(top)}")
    post(f"/api/folders?path={enc('ada/'+top)}&name={enc(tag)}")
    post(f"/api/folders?path={enc(mine)}&name=Inner")
    post(f"/api/files?name=Inner1.csv&as_is=1&folder={enc(inner)}", body=b"a,b\n")
    sib = f"{SIBLING}{tag.replace('-', '')[-6:]}"
    post(f"/api/folders?path=ada&name={enc(sib)}")
    post(f"/api/folders?path={enc(mine)}&name=Leaving")
    post(f"/api/files?name=Leave1.csv&as_is=1&folder={enc(mine + '/Leaving')}", body=b"a,b\n")
    post(f"/api/folders/sharing?path={enc(mine)}", {"people": {bob: "edit"}})
    # bob's own file
    u.ctx.clear_cookies(); u.sign_in(bob, bob + "password1")
    post(f"/api/files?name=Mine.csv&as_is=1&folder={bob}", body=b"x,y\n")
    u.open("drive")
    def state_text():
        return json.dumps(u.snapshot()) + "|" + u.pg.url
    def check(what):
        t = state_text(); print(f"CHECK {what}: url={u.pg.url!r} secret_present={SECRET in t} sibling_present={SIBLING in t} len={len(t)}", flush=True)
        assert SECRET not in t and SIBLING not in t, f"{what}: owner path on screen/URL/state"
    u.click_text("Shared with me"); time.sleep(2); u.shot("shared"); check("shared-with-me")
    targets = sorted((u.snapshot("targets") or {}).keys()); print("TARGETS", [t for t in targets if len(t) < 50][:40], flush=True)
    u.double_click_text(f"item:{tag}"); time.sleep(2); u.shot("folder"); check("opened shared folder")
    targets = sorted((u.snapshot("targets") or {}).keys()); print("TARGETS2", [t for t in targets if len(t) < 50][:40], flush=True)
    assert "item:Inner" in targets, "folder link Inner not shown"
    u.double_click_text("item:Inner"); time.sleep(2); u.shot("inner"); check("opened Inner")
    assert "item:Inner1.csv" in (u.snapshot("targets") or {}), "Inner not opened: no Inner1.csv"
    # the owner question: bob's own file moved into ada's shared folder
    mrows = sorted(t for t in (u.snapshot("targets") or {}) if t.startswith("drive:tree:row:m:"))
    print("MINE", mrows[:5], flush=True); assert mrows, "no My files tree row"
    u.click_text(mrows[0]); time.sleep(2)
    fid = None
    for f in u.snapshot("home") and []: pass
    lst = u.ctx.request.get(base + "/api/files").json()
    fid = next(f["id"] for f in lst["files"] if f["name"] == "Mine.csv")
    sf = next(x for x in lst["shared"]["folders"] if x.endswith("/" + tag))
    u.hook("home:move", files=[fid], to=sf); time.sleep(2); u.shot("owner-question")
    ask = u.snapshot("home.move_ask") or ""; print("MOVE_ASK", ask, flush=True)
    check("owner question")
    assert "Ada" in ask and "will own it" in ask, "owner question does not name Ada"
    # Round 5: ada moves a folder out of the share into a SIBLING of the secret folder (not
    # above the share); bob, back in the shared folder, sees it gone and never where it went.
    u.ctx.clear_cookies(); u.sign_in("ada")
    post(f"/api/folders/move?path={enc(mine + '/Leaving')}&to={enc('ada/' + sib)}")
    u.ctx.clear_cookies(); u.sign_in(bob, bob + "password1")
    u.open("drive"); u.click_text("Shared with me"); time.sleep(2)
    u.double_click_text(f"item:{tag}"); time.sleep(2); u.shot("after-sibling-move")
    targets = u.snapshot("targets") or {}
    assert "item:Inner" in targets and "item:Leaving" not in targets, f"sibling move not reflected: {sorted(targets)[:30]}"
    check("after sibling move")
    for path in ["/api/files", "/api/content-search?q=Leave1", "/api/bin"]:
        body = u.ctx.request.get(base + path).text()
        print(f"API {path}: secret_present={SECRET in body} sibling_present={SIBLING in body}", flush=True)
        assert SECRET not in body and sib not in body and SIBLING not in body, f"{path} shows the owner's folders"
    print("BROWSER CHECK PASS", u.br, flush=True)
