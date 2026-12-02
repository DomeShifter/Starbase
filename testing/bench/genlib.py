#!/usr/bin/env python3
"""Big-library bench: builds a fake picture library on the bench share (card 190).

Runs on the build box, never on a production server. It writes ONLY below the bench share (a CIFS
share mounted at BENCH_ROOT); any other target is refused.

    python3 -I testing/bench/genlib.py --size 18k            # James's shape: 18,413 pictures, 697 videos
    python3 -I testing/bench/genlib.py --size 18k --check    # counts only, writes nothing

Every file is unique (the bytes carry a counter, Photos skips identical files), and each has a
taken date inside its year/month folder. A rerun with the same size writes nothing new; the
manifest (counts + a checksum of every path and size) says what the library holds.
"""
import argparse
import hashlib
import io
import json
import os
import random
import shutil
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

BENCH_ROOT = "/srv/bench-share"
# size -> (pictures, videos, year/month folders, full-size pictures among the pictures)
SIZES = {"18k": (18413, 697, 199, 300), "50k": (50000, 1900, 240, 300), "100k": (100000, 3800, 300, 300)}
FIRST_YEAR = 2010
SIDECAR_EVERY = 33  # about 3% of pictures get an XMP sidecar
UNDATED_VIDEO_EVERY = 50  # about 2% of videos carry no date


class Refused(SystemExit):
    pass


def guard(root, allowed=BENCH_ROOT, mounts="/proc/mounts"):
    """The real path must be the bench share (or inside it) and that share must be a CIFS mount."""
    real = os.path.realpath(root)
    if real != allowed and not real.startswith(allowed + "/"):
        raise Refused(f"refused: {root} is not inside the bench share {allowed}")
    if mounts:
        with open(mounts) as f:
            kinds = {line.split()[1]: line.split()[2] for line in f if len(line.split()) > 2}
        if kinds.get(allowed) not in ("cifs", "smb3"):
            raise Refused(f"refused: {allowed} is not a CIFS mount (the bench must run over a network share)")
    return real


def folders(n):
    """n year/month folders from January FIRST_YEAR on: [(year, month), ...]."""
    return [(FIRST_YEAR + i // 12, 1 + i % 12) for i in range(n)]


def _ifd(entries, base):
    """A TIFF IFD (little endian) placed at offset `base`: entries [(tag, type, count, bytes)]."""
    entries = sorted(entries)
    data_at = base + 2 + 12 * len(entries) + 4
    head, extra = struct.pack("<H", len(entries)), b""
    for tag, typ, count, value in entries:
        if len(value) <= 4:
            head += struct.pack("<HHI", tag, typ, count) + value.ljust(4, b"\0")
        else:
            head += struct.pack("<HHII", tag, typ, count, data_at + len(extra))
            extra += value + (b"\0" if len(value) % 2 else b"")
    return head + struct.pack("<I", 0) + extra


def _rational(x):
    d, m = int(x), (x - int(x)) * 60
    return struct.pack("<IIIIII", d, 1, int(m), 1, int((m - int(m)) * 6000), 100)


def exif(n, taken, gps):
    """APP1 Exif segment: description with the counter (unique bytes), DateTimeOriginal, optional GPS."""
    ascii_ = lambda s: s.encode() + b"\0"
    desc = ascii_(f"starbase bench {n}")
    when = ascii_(taken)
    # IFD0 at 8: description, then pointers to the Exif (and GPS) IFDs placed after it.
    def ifd0(exif_at, gps_at):
        e = [(0x010E, 2, len(desc), desc), (0x8769, 4, 1, struct.pack("<I", exif_at))]
        if gps:
            e.append((0x8825, 4, 1, struct.pack("<I", gps_at)))
        return e
    probe = _ifd(ifd0(0, 0), 8)
    exif_at = 8 + len(probe)
    exif_ifd = _ifd([(0x9003, 2, len(when), when), (0x9004, 2, len(when), when)], exif_at)
    gps_at = exif_at + len(exif_ifd)
    body = _ifd(ifd0(exif_at, gps_at), 8) + exif_ifd
    if gps:
        lat, lon = gps
        body += _ifd([(1, 2, 2, b"N\0" if lat >= 0 else b"S\0"), (2, 5, 3, _rational(abs(lat))),
                      (3, 2, 2, b"E\0" if lon >= 0 else b"W\0"), (4, 5, 3, _rational(abs(lon)))], gps_at)
    tiff = b"II*\0" + struct.pack("<I", 8) + body
    seg = b"Exif\0\0" + tiff
    return b"\xff\xe1" + struct.pack(">H", len(seg) + 2) + seg


def with_exif(jpeg, app1):
    """Insert the APP1 segment after SOI (and after a JFIF APP0 if there is one)."""
    at = 2
    if jpeg[2:4] == b"\xff\xe0":
        at = 4 + struct.unpack(">H", jpeg[4:6])[0]
    return jpeg[:at] + app1 + jpeg[at:]


def base_jpegs(full):
    """A few plain pictures to dress with EXIF: tiny ones (~5 KB) and, if asked, 12-megapixel ones."""
    from PIL import Image, ImageDraw  # only the generator needs Pillow
    out = []
    size, q = ((4000, 3000), 80) if full else ((160, 120), 85)
    for k in range(6):
        im = Image.new("RGB", size, (40 * k % 256, 90 + 25 * k, 200 - 30 * k))
        d = ImageDraw.Draw(im)
        w, h = size
        for s in range(0, w, max(1, w // 24)):
            d.line([(s, 0), (w - s, h)], fill=((s * 7) % 256, (k * 50) % 256, (s * 3) % 256), width=max(1, w // 160))
        b = io.BytesIO()
        im.save(b, "JPEG", quality=q)
        out.append(b.getvalue())
    return out


def base_video():
    """One tiny MP4 made with ffmpeg; each copy gets its own date and a unique trailing box."""
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "v.mp4")
        subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=64x48:rate=10:duration=1",
                        "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-y", p], check=True)
        return open(p, "rb").read()


def video_bytes(base, n, epoch):
    """Set mvhd creation/modification time (seconds since 1904; 0 = no date) and add a unique free box."""
    b = bytearray(base)
    at = b.find(b"mvhd")
    if at > 0 and b[at + 4] == 0:
        t = 0 if epoch is None else epoch + 2082844800
        b[at + 8:at + 16] = struct.pack(">II", t, t)
    tail = f"starbase bench video {n}".encode()
    return bytes(b) + struct.pack(">I", 8 + len(tail)) + b"free" + tail


def sidecar(n, taken):
    return (f'<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">'
            f'<rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" '
            f'xmp:Rating="{1 + n % 5}" xmp:CreateDate="{taken}"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">'
            f'bench sidecar {n}</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>\n').encode()


def plan(size):
    """Every file of a size as (relative path, kind, n, taken 'YYYY:MM:DD HH:MM:SS', epoch, gps)."""
    import calendar
    pictures, videos, nfold, full = SIZES[size]
    months = folders(nfold)
    out = []
    for kind, count in (("pic", pictures), ("vid", videos)):
        for n in range(count):
            y, m = months[n % nfold]
            day, hh, mm = 1 + (n * 7) % 28, (n * 5) % 24, n % 60
            taken = f"{y:04d}:{m:02d}:{day:02d} {hh:02d}:{mm:02d}:{n % 60:02d}"
            epoch = calendar.timegm((y, m, day, hh, mm, n % 60))
            rng = random.Random(n * 2 + (kind == "vid"))
            gps = (round(rng.uniform(-60, 70), 4), round(rng.uniform(-170, 170), 4)) if kind == "pic" and n % 2 == 0 else None
            if kind == "pic":
                name = f"DSC_{n:06d}.jpg" if n < full else f"IMG_{n:06d}.jpg"
                out.append((f"{y:04d}/{m:02d}/{name}", "full" if n < full else "pic", n, taken, epoch, gps))
                if n % SIDECAR_EVERY == 5:
                    out.append((f"{y:04d}/{m:02d}/{name}.xmp", "xmp", n, taken, epoch, None))
            else:
                undated = n % UNDATED_VIDEO_EVERY == 7
                out.append((f"{y:04d}/{m:02d}/VID_{n:05d}.mp4", "vid", n, taken, None if undated else epoch, None))
    return out


def content(item, bases):
    path, kind, n, taken, epoch, gps = item
    if kind in ("pic", "full"):
        b = bases[kind]
        return with_exif(b[n % len(b)], exif(n, taken, gps))
    if kind == "vid":
        return video_bytes(bases["vid"], n, epoch)
    return sidecar(n, taken)


def manifest(lib, items, sizes):
    h = hashlib.sha256()
    for path, size in sorted(sizes.items()):
        h.update(f"{path}\t{size}\n".encode())
    count = lambda k: sum(1 for i in items if i[1] in k)
    return {"pictures": count(("pic", "full")), "full_size": count(("full",)), "videos": count(("vid",)),
            "sidecars": count(("xmp",)), "folders": len({os.path.dirname(i[0]) for i in items}),
            "bytes": sum(sizes.values()), "checksum": h.hexdigest()}


def build(lib, size, bases, workers=8):
    """Write what is missing (or the wrong size); returns (written, manifest)."""
    items = plan(size)
    for d in sorted({os.path.dirname(i[0]) for i in items}):
        os.makedirs(os.path.join(lib, d), exist_ok=True)
    sizes, written = {}, [0]

    def one(item):
        data = content(item, bases)
        p = os.path.join(lib, item[0])
        try:
            same = os.path.getsize(p) == len(data)
        except OSError:
            same = False
        if not same:
            with open(p + ".part", "wb") as f:
                f.write(data)
            os.replace(p + ".part", p)
            written[0] += 1
            if item[4] is not None:
                os.utime(p, (item[4], item[4]))
        return item[0], len(data)

    with ThreadPoolExecutor(workers) as ex:
        sizes = dict(ex.map(one, items))
    man = manifest(lib, items, sizes)
    man["size"] = size
    with open(os.path.join(lib, "manifest.json.part"), "w") as f:
        json.dump(man, f, indent=1)
    os.replace(os.path.join(lib, "manifest.json.part"), os.path.join(lib, "manifest.json"))
    return written[0], man


def check(lib, size):
    """The files on the share against the plan: (missing, wrong size) counts; the manifest must agree."""
    items = plan(size)
    missing = sum(1 for i in items if not os.path.exists(os.path.join(lib, i[0])))
    try:
        man = json.load(open(os.path.join(lib, "manifest.json")))
    except (OSError, ValueError):
        man = None
    return missing, man


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--size", choices=sorted(SIZES), default="18k")
    ap.add_argument("--root", default=BENCH_ROOT)
    ap.add_argument("--check", action="store_true", help="count only, write nothing")
    ap.add_argument("--workers", type=int, default=8)
    a = ap.parse_args()
    root = guard(a.root)
    lib = os.path.join(root, f"lib-{a.size}")
    if a.check:
        missing, man = check(lib, a.size)
        print(json.dumps({"missing": missing, "manifest": man}))
        sys.exit(0 if missing == 0 and man else 1)
    local = shutil.disk_usage("/")
    if local.free < 0.10 * local.total:
        raise Refused("refused: the build box has less than 10% disk free")
    need = 1.2 * (SIZES[a.size][0] * 6000 + SIZES[a.size][3] * 1_500_000 + SIZES[a.size][1] * 12000)
    if shutil.disk_usage(root).free < need and not os.path.exists(os.path.join(lib, "manifest.json")):
        raise Refused(f"refused: the bench share has less than {need / 1e9:.1f} GB free")
    bases = {"pic": base_jpegs(False), "full": base_jpegs(True), "vid": base_video()}
    written, man = build(lib, a.size, bases, a.workers)
    print(json.dumps({"written": written, **man}))


if __name__ == "__main__":
    main()
