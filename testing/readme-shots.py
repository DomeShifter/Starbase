#!/usr/bin/env python3
"""README screenshots (cards 131, 370): demo files + shots at 1280x800 into docs/images/.

    python3 -I testing/readme-shots.py --testn 55            # from the worktree; runs on the browser box via starbase_ui
    python3 -I testing/readme-shots.py --testn 55 --photos DIR   # also the dark Photos shot, from the CC0 pictures in DIR

Demo content is for people who run their own servers, all of it invented: a homelab inventory (Homelab.xlsx), a restore
runbook (Restore runbook.docx), a short deck (Why self-host.pptx), a project board (Homelab projects.kanban) and a
notebook of snippets (Compose snippets.notes), for the generic account ada. Addresses are RFC 5737 examples (192.0.2.x,
198.51.100.x), names are generic (pve1, nas) and domains are example.com. Files are made with openpyxl / python-docx /
python-pptx (pip --target ./lib on the browser box), uploaded with as_is=1, then shot: hero (Drive home with the app
switcher open), sheets, docs, slides, kanban, notes (light) and photos (dark, only with --photos).
--photos DIR: the pictures listed in docs/images/CREDITS.md (CC0, Wikimedia Commons), downloaded beforehand.
Afterwards: compress each PNG (<300 KB) and LOOK at every one for names/IPs/hostnames before committing.
"""
import glob, json, os, sys, time

TOOLS = os.path.expanduser("~/.claude/tools")
sys.path.insert(0, TOOLS) if not os.path.exists("starbase_ui.py") else None
sys.path.insert(0, os.path.join(os.getcwd(), "lib"))
import starbase_ui
from starbase_ui import Session

NAMES = {"xlsx": "Homelab.xlsx", "docx": "Restore runbook.docx", "pptx": "Why self-host.pptx",
         "kanban": "Homelab projects.kanban", "notes": "Compose snippets.notes"}
RD = "/tmp/rm370-shots"  # /tmp exists and is writable on both browser boxes (CT105 and the FW16 container)

# Host, role, CPU, disks, disk health, watts (all invented; whole numbers only, so the shot reads the same in every number format)
HOSTS = [("pve1", "Proxmox host", "8 cores", "2 x 2 TB NVMe", "Good", 65),
         ("pve2", "Proxmox host", "4 cores", "1 x 1 TB NVMe", "Good", 38),
         ("nas", "File server (ZFS)", "4 cores", "4 x 8 TB HDD", "Watch", 48),
         ("backup", "Off-site backups", "2 cores", "2 x 4 TB HDD", "Good", 12),
         ("pi-dns", "DNS and ad blocking", "4 cores (ARM)", "32 GB SD card", "Replace", 3),
         ("router", "Firewall", "4 cores", "64 GB SSD", "Good", 15),
         ("switch", "10 GbE switch", "-", "-", "Good", 22),
         ("ups", "Battery backup", "-", "-", "Good", 9)]


def make_files(d):
    from openpyxl import Workbook
    from openpyxl.chart import BarChart, Reference
    from openpyxl.formatting.rule import CellIsRule
    from openpyxl.styles import Font, PatternFill
    from openpyxl.worksheet.datavalidation import DataValidation
    wb = Workbook(); ws = wb.active; ws.title = "Servers"
    ws.append(["Host", "Role", "CPU", "Disks", "Disk health", "Watts", "kWh a year", "Cost a year"])
    for i, (h, role, cpu, disks, health, w) in enumerate(HOSTS, start=2):
        ws.append([h, role, cpu, disks, health, w, f"=F{i}*24*365/1000", f"=ROUND(G{i}*$K$2/100,0)"])
    n = len(HOSTS) + 1
    ws.append(["Total", "", "", "", "", f"=SUM(F2:F{n})", f"=SUM(G2:G{n})", f"=SUM(H2:H{n})"])
    ws["J2"], ws["K2"] = "Pence per kWh", 28
    for c in list(ws[1]) + list(ws[n + 1]) + [ws["J2"]]: c.font = Font(bold=True)
    for row in ws.iter_rows(min_row=2, max_row=n + 1, min_col=8, max_col=8):
        for c in row: c.number_format = "#,##0"
    for row in ws.iter_rows(min_row=2, max_row=n + 1, min_col=7, max_col=7):
        for c in row: c.number_format = "#,##0"
    widths = {"A": 10, "B": 20, "C": 15, "D": 15, "E": 12, "F": 8, "G": 12, "H": 12, "J": 15, "K": 8}
    for col, w in widths.items(): ws.column_dimensions[col].width = w
    for word, colour in (("Good", "C8E6C9"), ("Watch", "FFE0B2"), ("Replace", "F4C7C3")):
        ws.conditional_formatting.add(f"E2:E{n}", CellIsRule(operator="equal", formula=[f'"{word}"'], fill=PatternFill("solid", fgColor=colour)))
    dv = DataValidation(type="list", formula1='"Good,Watch,Replace"'); ws.add_data_validation(dv); dv.add(f"E2:E{n}")
    ch = BarChart(); ch.title = "Power cost a year"; ch.legend = None
    ch.add_data(Reference(ws, min_col=8, min_row=1, max_row=n), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=n)); ch.width, ch.height = 13, 7
    ws.add_chart(ch, f"A{n + 3}")
    wb.save(f"{d}/{NAMES['xlsx']}")

    import docx
    from docx.shared import Pt, RGBColor
    from docx.oxml.ns import qn
    from docx.oxml import OxmlElement
    doc = docx.Document(); doc.add_heading("Restore runbook: file server", 0)
    doc.add_paragraph("Use this when the file server (nas, 192.0.2.20) has lost its data pool and the disks have been "
                      "replaced. The nightly backups live on the backup box (198.51.100.30). Expect about two hours.")
    doc.add_heading("Before you start", 1)
    for t in ("Check the last good backup in the backup log", "Tell everyone that files are read-only until the restore ends",
              "Have the repository password from the password manager"):
        doc.add_paragraph(t, style="List Bullet")
    doc.add_heading("Steps", 1)

    def code(text):
        p = doc.add_paragraph(); r = p.add_run(text); r.font.name = "Courier New"; r.font.size = Pt(10)
        r.font.color.rgb = RGBColor(0x1F, 0x3A, 0x5F)
        sh = OxmlElement("w:shd"); sh.set(qn("w:val"), "clear"); sh.set(qn("w:fill"), "EEF1F4"); p._p.get_or_add_pPr().append(sh)
    doc.add_paragraph("Create the new pool and dataset.", style="List Number")
    code("zpool create tank raidz2 sda sdb sdc sdd\nzfs create tank/files")
    doc.add_paragraph("List the snapshots and pick the newest one.", style="List Number")
    code("restic -r sftp:backup.example.com:/srv/restic snapshots")
    doc.add_paragraph("Restore it into the new dataset.", style="List Number")
    code("restic -r sftp:backup.example.com:/srv/restic restore latest --target /tank/files")
    doc.add_heading("Checks afterwards", 1)
    tb = doc.add_table(rows=1, cols=3); tb.style = "Light Grid Accent 1"
    for c, t in zip(tb.rows[0].cells, ("What", "How", "Expected")): c.text = t
    for a, b, e in (("File count", "find /tank/files | wc -l", "Within 1% of the log"),
                    ("Shares", "Open \\\\nas\\files from a laptop", "Folders appear"),
                    ("Scrub", "zpool scrub tank", "No errors")):
        r = tb.add_row().cells; r[0].text, r[1].text, r[2].text = a, b, e
    doc.save(f"{d}/{NAMES['docx']}")

    from pptx import Presentation
    from pptx.dml.color import RGBColor as PColor
    from pptx.util import Pt as PPt
    pr = Presentation()

    def paint(slide, rgb, text_rgb):
        f = slide.background.fill; f.solid(); f.fore_color.rgb = PColor(*rgb)
        for sh in slide.shapes:
            if sh.has_text_frame:
                for p in sh.text_frame.paragraphs:
                    for r in p.runs: r.font.color.rgb = PColor(*text_rgb)
    s = pr.slides.add_slide(pr.slide_layouts[0])
    s.shapes.title.text = "Why self-host?"
    s.placeholders[1].text = "Your files, your server, your rules"
    paint(s, (0x1E, 0x3A, 0x5F), (0xFF, 0xFF, 0xFF))
    for title, body in (("What you get", "Files in open formats (.xlsx, .docx, .pptx)\nNo per-seat fees\nWorks on the hardware you already own\nBackups you control"),
                        ("What it takes", "One small server or NAS\nAbout an hour to set up\nA few minutes a month for updates"),
                        ("Next steps", "Try it on a spare machine\nMove one shared folder\nInvite the family")):
        s = pr.slides.add_slide(pr.slide_layouts[1]); s.shapes.title.text = title; s.placeholders[1].text = body
        for p in s.placeholders[1].text_frame.paragraphs:
            for r in p.runs: r.font.size = PPt(26)
        paint(s, (0xF5, 0xF7, 0xFA), (0x1E, 0x3A, 0x5F))
    pr.save(f"{d}/{NAMES['pptx']}")

    num = iter(range(1, 100))
    card = lambda t, label="", due="", items=(), done=0: {"title": t, "number": next(num), "description": "", "label": label, "due": due,
                                                          "checklist": [[i < done, x] for i, x in enumerate(items)]}
    board = {"numbering": True, "last_number": 0, "archive": [], "columns": [
        {"name": "To do", "limit": None, "colour": [187, 222, 251], "cards": [
            card("Replace the SD card in pi-dns", "Hardware", "2027-01-09", ("Order a USB SSD", "Clone the card", "Swap and test")),
            card("Test a restore from the off-site copy", "Backups", "2027-01-16"),
            card("Try a second Proxmox node for failover", "Compute"), card("Power graphs for every host", "Power")]},
        {"name": "In progress", "limit": 3, "colour": [255, 224, 178], "cards": [
            card("Move the media library to the new pool", "Storage", "2026-12-28", ("Copy files", "Check counts", "Switch the share"), 2),
            card("VLAN for smart-home devices", "Network", items=("Create VLAN 30", "Firewall rules", "Move devices"), done=1)]},
        {"name": "Done", "limit": None, "colour": [200, 230, 201], "cards": [card("UPS shuts the servers down cleanly", "Power"),
                                                                              card("Nightly snapshots of every VM", "Backups")]}]}
    board["last_number"] = next(num) - 1
    open(f"{d}/{NAMES['kanban']}", "w").write(json.dumps(board))
    note = lambda i, t, text="", items=(), colour=None, pinned=False, labels=(): {
        "id": f"n{i}", "title": t, "text": text, "items": [[False, x] for x in items], **({"colour": colour} if colour else {}),
        "pinned": pinned, "state": "active", "labels": list(labels)}
    book = {"format": 1, "labels": ["Docker", "Checks"], "notes": [
        note(1, "Starbase", "services:\n  starbase:\n    image: ghcr.io/domeshifter/starbase:latest\n    ports: [\"8080:8080\"]\n"
             "    volumes:\n      - ./data:/data\n      - ./backups:/backups\n    restart: unless-stopped", colour="blue", pinned=True, labels=("Docker",)),
        note(2, "Monthly checks", items=("Read the SMART report", "Apply updates", "Test one restore", "Check UPS battery"),
             colour="sage", pinned=True, labels=("Checks",)),
        note(3, "Postgres", "services:\n  db:\n    image: postgres:17\n    environment:\n      POSTGRES_PASSWORD_FILE: /run/secrets/db\n"
             "    volumes: [\"./pg:/var/lib/postgresql/data\"]", colour="amber", labels=("Docker",)),
        note(4, "Reverse proxy", "files.example.com  ->  192.0.2.20:8080\nphotos.example.com ->  192.0.2.20:8080", colour="pink"),
        note(5, "Useful commands", "docker compose pull && docker compose up -d\ndocker system df\nzpool status -x")]}
    open(f"{d}/{NAMES['notes']}", "w").write(json.dumps(book))


def remote(testn, photos):
    os.makedirs("lib", exist_ok=True); make_files(".")
    out = "readme"
    with Session("chromium", testn=testn, outdir=out, theme="light") as s:
        s.sign_in("ada"); s.open("drive")
        # Numbers written the English (UK) way: other tests on a shared server may have left ada on "1.234,56".
        fm = s.pg.request.get(f"{s.base}/api/me/settings").json().get("settings", {}).get("sheets.formats") or {}
        print("sheets.formats was:", json.dumps(fm)[:300])
        v = fm.get("v")
        if isinstance(v, dict) and (v.get("separators") or v.get("locale")):
            v = {**v, "separators": 0, "locale": 0}
            r = s.pg.request.post(f"{s.base}/api/me/settings", data=json.dumps({"changes": {"sheets.formats": {"v": v}}}),
                                  headers={"Content-Type": "application/json"})
            print("sheets.formats reset:", r.status, r.text()[:200])
        # A re-run on the same server: earlier copies of the demo files (and the seed's sample files) go to the Bin first,
        # so the Drive shot shows one of each.
        stems = tuple(n.rsplit(".", 1)[0] for n in NAMES.values()) + ("Sample deck", "Sample doc", "Savings")
        if os.path.exists("photo_names.json"):
            stems += tuple(json.load(open("photo_names.json")))  # pictures an older run put in My files
        files = s.pg.request.get(f"{s.base}/api/files").json().get("files", [])
        print("a file entry:", {k: files[0].get(k) for k in ("name", "folder", "owner")} if files else None)
        old = [f["id"] for f in files if f.get("folder") in ("ada", "", None) and f.get("name", "").startswith(stems)]
        if old:
            r = s.pg.request.post(f"{s.base}/api/files/batch", data=json.dumps({"op": "bin", "ids": old}),
                                  headers={"Content-Type": "application/json"}, timeout=90000)
            print("binned earlier copies:", len(old), r.status, r.text()[:200])
            time.sleep(3)
        ids = {}
        for k, n in NAMES.items():
            if k == "notes":
                continue  # notebooks live in Notes' own store (card 311), not in Drive: made below through api/notes
            r = s.pg.request.post(f"{s.base}/api/files?folder=ada&name={n}&as_is=1", data=open(n, "rb").read())
            assert r.ok, f"upload {n}: {r.status} {r.text()[:200]}"
            ids[k] = r.json().get("id")
        # Idempotent: earlier notebooks of that name (and "(2)", "(3)" copies) go to the Bin first.
        rows = s.pg.request.get(f"{s.base}/api/notes").json().get("rows", [])
        for row in rows:
            if str(row.get("name", "")).startswith("Compose snippets") and row.get("id"):
                d = s.pg.request.delete(f"{s.base}/api/notes/{row['id']}")
                print("binned earlier notebook:", row.get("name"), d.status)
        # Spelling marks off for the shots (the homelab words would be underlined red).
        sp = s.pg.request.post(f"{s.base}/api/me/settings", data=json.dumps({"changes": {"spell": {"v": {"on": False}}}}),
                               headers={"Content-Type": "application/json"})
        print("spelling off:", sp.status, sp.text()[:120])
        r = s.pg.request.post(f"{s.base}/api/notes", data=json.dumps({"name": "Compose snippets", "request": f"rm370-{int(time.time())}"}))
        assert r.ok, f"new notebook: {r.status} {r.text()[:200]}"
        ids["notes"] = r.json()["id"]
        cur = s.pg.request.get(f"{s.base}/api/notes/{ids['notes']}")
        book = json.load(open(NAMES["notes"])); book = {**cur.json(), "labels": book["labels"], "notes": book["notes"]}
        put = s.pg.request.put(f"{s.base}/api/notes/{ids['notes']}", data=json.dumps(book),
                               headers={"If-Match": cur.headers.get("etag", "").strip('"')})
        assert put.status == 200, f"notebook save: {put.status} {put.text()[:200]}"
        print("made", ids)
        s.open("drive", path=f"/?file={ids['xlsx']}&test"); time.sleep(14); s.shot("sheets")
        s.open("docs", path=f"/docs/?file={ids['docx']}&test"); time.sleep(10); s.shot("docs")
        s.open("slides", path=f"/slides/?file={ids['pptx']}&test"); time.sleep(4); s.key("Escape"); s.pg.mouse.click(1200, 650); time.sleep(8); s.shot("slides")
        s.open("drive", path=f"/?board={ids['kanban']}&test"); time.sleep(6); s.pg.mouse.move(1270, 790); time.sleep(1); s.shot("kanban")
        s.open("drive", path=f"/?notes={ids['notes']}&test"); time.sleep(6); s.pg.mouse.move(1270, 790); time.sleep(1); s.shot("notes")
        # Drive last, so the files opened above show their own preview pictures on the tiles.
        s.open("drive"); time.sleep(6); s.pg.mouse.move(1270, 790); time.sleep(1); s.shot("hero")
    if not photos:
        return
    with Session("chromium", testn=testn, outdir=out, theme="dark") as s:
        s.sign_in("ada")
        names = json.load(open("photo_names.json"))
        for i, nm in enumerate(names):
            f = f"photo_{i:02d}.jpg"
            s.pg.request.post(f"{s.base}/api/files?folder=ada/Photos&name={nm}&as_is=1", data=open(f, "rb").read())
        s.open("drive", tab="photos"); s.hook("home:photos:enable"); time.sleep(16); s.pg.mouse.move(1100, 30); time.sleep(1.5); s.shot("photos")


if __name__ == "__main__":
    a = sys.argv[1:]
    testn = a[a.index("--testn") + 1] if "--testn" in a else "21"
    if "--remote" in a:
        remote(testn, "--photos" in a)
    else:
        extra, argv = {}, ["--testn", testn]
        if "--photos" in a:
            pdir = a[a.index("--photos") + 1]
            # ship_and_run writes extra files with an unquoted shell name: plain names here, the real names in a JSON list
            pics = sorted(glob.glob(os.path.join(pdir, "*.jpg")))
            assert pics, f"no .jpg files in {pdir}"
            extra = {f"photo_{i:02d}.jpg": open(p, "rb").read() for i, p in enumerate(pics)}
            extra["photo_names.json"] = json.dumps([os.path.basename(p) for p in pics]).encode()
            argv.append("--photos")
        starbase_ui.ct(f"mkdir -p {RD} && /opt/pw/bin/python -m pip install -q --target {RD}/lib openpyxl python-docx python-pptx")
        rc = starbase_ui.ship_and_run(__file__, argv, rd=RD, pyname="shots.py", extra=extra,
                                      shots_to=os.path.expanduser("~/.cache/starbase-shots/rm370"), shots_dir="readme")
        sys.exit(rc)
