"""J03 smoke: upload a picture, a .xlsx and a .docx with the file picker into a new folder; all listed; folder count +3.
The same picture again: the "already in your library" card (card 193 step 5) holds it; "Skip them" sends nothing,
"Upload anyway" keeps it as pic (2).jpg and never overwrites the first. The picture is unique per run AND browser (both browsers share one run id), so
runs on one server never see each other's copy as a duplicate."""
import os, tempfile, time
import fixtures
from steps import check, api, files, new_folder, q, pick_files

JOURNEY = {"id": "J03", "app": "Drive upload", "smoke": True}


def in_folder(s, folder):
    return sorted((f["name"], f.get("size")) for f in files(s) if f.get("folder") == folder)


def run(s):
    s.sign_in("ada")
    folder = new_folder(s, "J03-up")
    tmp = tempfile.mkdtemp(prefix="j03-")
    seed = f"{s.unique('j03')}-{s.br}"; pic = os.path.join(tmp, "pic.jpg"); fixtures._save(fixtures._image(320, 240, seed, seed), pic)
    sheet = os.path.join(tmp, fixtures.sheet(tmp)[0]); doc = os.path.join(tmp, fixtures.docs(tmp)[0])
    want = {os.path.basename(p): os.path.getsize(p) for p in (pic, sheet, doc)}
    before = len(in_folder(s, folder))
    s.open("drive", path="/?test&dir=" + q(folder))
    pick_files(s, [pic, sheet, doc])
    check(s.wait_for(lambda: len(in_folder(s, folder)) == before + 3, secs=40), "folder holds 3 more files", in_folder(s, folder))
    got = dict(in_folder(s, folder))
    check(got == want, "names and sizes match what was picked", (got, want))
    s.hook("home:folder", path=folder); s.hook("home:refresh")
    names = lambda: [f["name"] for f in (s.snapshot("home.files") or [])]
    check(s.wait_for(lambda: all(n in names() for n in want), secs=15), "all 3 listed in Drive", names())
    s.shot("j03-listed")
    # the same picture again: the duplicate card holds it until a choice; nothing is sent before the click
    tg = lambda: s.snapshot("targets") or {}
    pick_files(s, [pic])
    check(s.wait_for(lambda: "Skip them" in tg() and "Upload anyway" in tg(), secs=40), "card offers Skip them and Upload anyway", sorted(tg())[:20])
    time.sleep(2)
    check(len(in_folder(s, folder)) == before + 3, "nothing sent while the card waits", in_folder(s, folder))
    s.shot("j03-dup-card")
    s.click_text("Skip them")
    check(s.wait_for(lambda: "Skip them" not in tg(), secs=20), "card closed after Skip them")
    time.sleep(3)
    check(len(in_folder(s, folder)) == before + 3, "Skip them sent nothing", in_folder(s, folder))
    # and again, "Upload anyway": kept as a second file with a new name, the first one untouched (never an overwrite)
    pick_files(s, [pic])
    check(s.wait_for(lambda: "Upload anyway" in tg(), secs=40), "card shown again for the same picture", sorted(tg())[:20])
    s.click_text("Upload anyway")
    check(s.wait_for(lambda: len(in_folder(s, folder)) == before + 4, secs=30), "Upload anyway arrived as a 4th file", in_folder(s, folder))
    now = dict(in_folder(s, folder))
    check(now.get("pic.jpg") == want["pic.jpg"] and "pic (2).jpg" in now, "first picture untouched, copy named pic (2).jpg", now)
    s.shot("j03-after-second-upload")


def _photos(s, folder):
    st, b = api(s, "GET", "api/photos?folder=" + q(folder) + "&sub=1")
    return (b or {}).get("photos", [])
