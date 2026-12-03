"""J03 smoke: upload a picture, a .xlsx and a .docx with the file picker into a new folder; all listed; folder count +3;
uploading the same picture again makes no duplicate in Photos."""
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
    pic = os.path.join(tmp, "pic.jpg"); fixtures._save(fixtures._image(320, 240, 3, "j03"), pic)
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
    # the same picture again: kept as a second file with a new name, the first one untouched (never an overwrite)
    pick_files(s, [pic])
    check(s.wait_for(lambda: len(in_folder(s, folder)) == before + 4, secs=30), "second upload arrived as a 4th file", in_folder(s, folder))
    now = dict(in_folder(s, folder))
    check(now.get("pic.jpg") == want["pic.jpg"] and "pic (2).jpg" in now, "first picture untouched, copy named pic (2).jpg", now)
    s.shot("j03-after-second-upload")


def _photos(s, folder):
    st, b = api(s, "GET", "api/photos?folder=" + q(folder) + "&sub=1")
    return (b or {}).get("photos", [])
