#!/usr/bin/env python3
"""Cut the detailed world map for Photos > Places out of an open map file, and describe it in maps.json.

    python3 worldmap-tiles.py cut  --build https://build.protomaps.com/20261225.pmtiles \\
                                   --level 6 --version 2026-12 --out DIR
    python3 worldmap-tiles.py cut  --build DIR/some-local-copy.pmtiles ...      (a file works too)
    python3 worldmap-tiles.py list --version 2026-12 --json ../map/maps.json FILE...
    python3 worldmap-tiles.py check FILE...           (reads every piece back)
    python3 worldmap-tiles.py self-test

What it reads: one dated Protomaps basemap build (PMTiles v3, OpenStreetMap data, ODbL 1.0, with
Natural Earth, public domain, at the far zooms). They ask people to keep a copy instead of using
their server from an app, so this script is run by hand about twice a year, reads only the levels
asked for (45 MB for level 6) and the result goes into a release of this project.

What it keeps: see `keep`. The shapes themselves are not touched, only left out as a whole; the
result is a smaller database made from OpenStreetMap and stays under the ODbL (../map/README.txt).

The same input gives the same bytes (with the same zlib). Only the standard library is used.
Format: PMTiles v3 (https://github.com/protomaps/PMTiles), pieces are gzipped Mapbox Vector Tiles.
"""
import argparse
import hashlib
import http.client
import json
import os
import struct
import sys
import tempfile
import time
import urllib.request
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
CREDIT = "© OpenStreetMap"
LICENSE = "ODbL-1.0"
# What the server must understand to draw the file. One it doesn't know is never opened.
FORMAT = 1
# GitHub takes files "under 2 GiB"; the margin is ours.
MOST = 1_900_000_000
# Larger maps are fetched and checked in parts of this size.
PART = 16 * 1024 * 1024
NAMES = {6: "Cities", 8: "Towns", 10: "Villages"}
READ_AHEAD = 8 * 1024 * 1024
LEAF = 2048

GREEN = ("park", "nature_reserve", "national_park", "glacier")
ROADS = ("highway", "major_road", "minor_road")


def keep(layer, shape, a):
    """The attributes kept of one feature, or None to leave it out. shape: 1 point, 2 line, 3 area."""
    kind = a.get("kind")
    if layer == "earth":
        return () if shape == 3 else None
    if layer == "water":
        if shape == 3 or (shape == 2 and kind in ("river", "canal")):
            return ()
        return None
    if layer == "landuse":
        return ("kind",) if shape == 3 and kind in GREEN else None
    if layer == "boundaries":
        return ("kind",) if kind in ("country", "region") else None
    if layer == "roads":
        return ("kind", "kind_detail") if shape == 2 and kind in ROADS else None
    if layer == "places":
        if kind not in ("country", "region", "locality"):
            return None
        same = a.get("name:en") == a.get("name")
        return ("kind", "population_rank", "min_zoom", "name") + (() if same else ("name:en",))
    return None


# --- protocol buffers and vector tiles ---------------------------------------------------------


def varint(b, i):
    x = k = 0
    while True:
        c = b[i]
        i += 1
        x |= (c & 127) << k
        k += 7
        if c < 128:
            return x, i


def fields(b):
    i, n = 0, len(b)
    while i < n:
        t, i = varint(b, i)
        w = t & 7
        if w == 0:
            v, i = varint(b, i)
            yield t >> 3, v
        elif w in (1, 5):
            size = 8 if w == 1 else 4
            yield t >> 3, b[i : i + size]
            i += size
        elif w == 2:
            size, i = varint(b, i)
            if i + size > n:
                raise ValueError("a field runs past the end")
            yield t >> 3, b[i : i + size]
            i += size
        else:
            raise ValueError(f"wire type {w}")


def vi(x):
    o = bytearray()
    while x > 127:
        o.append(x & 127 | 128)
        x >>= 7
    o.append(x)
    return bytes(o)


def ld(field, b):
    return vi(field << 3 | 2) + vi(len(b)) + b


def packed(b):
    out, i = [], 0
    while i < len(b):
        v, i = varint(b, i)
        out.append(v)
    return out


def value(raw):
    for f, v in fields(raw):
        if f == 1:
            return v.decode("utf8", "replace")
        if f == 2:
            return struct.unpack("<f", v)[0]
        if f == 3:
            return struct.unpack("<d", v)[0]
        if f in (4, 5):
            return v
        if f == 6:
            return (v >> 1) ^ -(v & 1)
        if f == 7:
            return bool(v)
    return None


def cut_piece(b, ours=False):
    """One unpacked piece with only what `keep` names. Empty when nothing is left.
    ours: the piece was cut before. Its rivers and canals are lines without a kind, and stay."""
    out = b""
    for f, layer in fields(b):
        if f != 3:
            continue
        name, keys, vals, feats, extent = "", [], [], [], 4096
        for g, x in fields(layer):
            if g == 1:
                name = x.decode()
            elif g == 2:
                feats.append(x)
            elif g == 3:
                keys.append(x.decode())
            elif g == 4:
                vals.append(x)
            elif g == 5:
                extent = x
        ks, vs, body = {}, {}, []
        for feat in feats:
            shape, tags, geometry = 0, [], b""
            for g, x in fields(feat):
                if g == 2:
                    tags = packed(x)
                elif g == 3:
                    shape = x
                elif g == 4:
                    geometry = x
            raw = {keys[k]: vals[v] for k, v in zip(tags[::2], tags[1::2])}
            about = {k: value(v) for k, v in raw.items() if k in ("kind", "name", "name:en")}
            if ours and name == "water" and shape == 2 and not raw:
                about["kind"] = "river"
            want = keep(name, shape, about)
            if want is None:
                continue
            t = b"".join(vi(ks.setdefault(k, len(ks))) + vi(vs.setdefault(raw[k], len(vs))) for k in want if k in raw)
            body.append(ld(2, (ld(2, t) if t else b"") + b"\x18" + vi(shape) + ld(4, geometry)))
        if body:
            out += ld(
                3,
                b"\x78\x02"
                + ld(1, name.encode())
                + b"".join(body)
                + b"".join(ld(3, k.encode()) for k in ks)
                + b"".join(ld(4, v) for v in vs)
                + b"\x28"
                + vi(extent),
            )
    return out


def pack(b):
    z = zlib.compressobj(9, zlib.DEFLATED, 31)
    return z.compress(b) + z.flush()


def unpack(b):
    return zlib.decompress(b, 47)


# --- PMTiles v3 --------------------------------------------------------------------------------


class Source:
    """Reads a PMTiles file, on disk or over HTTPS with range requests."""

    def __init__(self, where):
        self.where, self.asked = where, 0
        self.web = where.startswith(("https://", "http://"))
        self.file = None if self.web else open(where, "rb")
        self.start = self.chunk = None
        h = self.get(0, 16384)
        if h[:8] != b"PMTiles\x03":
            sys.exit(f"{where}: not a PMTiles v3 file")
        f = struct.unpack("<11Q", h[8:96])
        self.root_at, self.root_len, self.meta_at, self.meta_len, self.leaf_at, self.leaf_len, self.data_at, self.data_len = f[:8]
        self.clustered, self.index_packing, self.piece_packing, kind, self.lowest, self.highest = h[96:102]
        if self.index_packing not in (1, 2) or self.piece_packing not in (1, 2) or kind != 1:
            sys.exit(f"{where}: packing {self.index_packing}/{self.piece_packing} or kind {kind} not supported")
        self.root = self.index(self.get(self.root_at, self.root_len))

    def get(self, at, size):
        if not self.web:
            self.file.seek(at)
            return self.file.read(size)
        for attempt in range(5):
            try:
                ask = urllib.request.Request(self.where, headers={"Range": f"bytes={at}-{at + size - 1}", "User-Agent": "map-cut/1"})
                with urllib.request.urlopen(ask, timeout=60) as r:
                    if r.status != 206 or not r.headers.get("Content-Range", "").startswith(f"bytes {at}-"):
                        raise OSError(f"asked for a range, got {r.status} {r.headers.get('Content-Range')}")
                    b = r.read(size)
                    # A connection that ends early gives a short answer without an error.
                    if len(b) != int(r.headers.get("Content-Length", len(b))):
                        raise OSError(f"the connection ended after {len(b)} bytes")
                self.asked += len(b)
                return b
            except (OSError, http.client.HTTPException) as e:
                if attempt == 4:
                    raise
                print(f"again in {2 ** attempt} s: {e}", file=sys.stderr)
                time.sleep(2**attempt)

    def index(self, b):
        """[first piece, offset, length, run]; run 0 = another index."""
        if self.index_packing == 2:
            b = unpack(b)
        n, i = varint(b, 0)
        cols = []
        for _ in range(4):
            col = []
            for _ in range(n):
                v, i = varint(b, i)
                col.append(v)
            cols.append(col)
        out, at = [], 0
        for j in range(n):
            at += cols[0][j]
            off = out[-1][1] + out[-1][2] if j and cols[3][j] == 0 else cols[3][j] - 1
            out.append((at, off, cols[2][j], cols[1][j]))
        return out

    def entries(self, end, index=None):
        """Every entry for pieces before number `end`, in order."""
        for e in self.root if index is None else index:
            if e[0] >= end:
                return
            if e[3]:
                yield e
            else:
                yield from self.entries(end, self.index(self.get(self.leaf_at + e[1], e[2])))

    def piece(self, off, size, end):
        """A piece's bytes as stored; reads ahead, for pieces asked for in order. end: no reading past it."""
        if self.start is None or off < self.start or off + size > self.start + len(self.chunk):
            self.start, self.chunk = off, self.get(self.data_at + off, max(size, min(READ_AHEAD, end - off)))
        b = self.chunk[off - self.start : off - self.start + size]
        if len(b) != size:
            raise OSError("the file ends in the middle of a piece")
        return b


def first(z):
    """The number of the first piece of level z."""
    return (4**z - 1) // 3


def write_index(entries):
    b, last = bytearray(vi(len(entries))), 0
    for e in entries:
        b += vi(e[0] - last)
        last = e[0]
    for e in entries:
        b += vi(e[3])
    for e in entries:
        b += vi(e[2])
    for j, e in enumerate(entries):
        b += vi(0 if j and e[1] == entries[j - 1][1] + entries[j - 1][2] else e[1] + 1)
    return pack(bytes(b))


def digest(path):
    """Size, checksum of the whole, checksums of the parts."""
    whole, parts, size = hashlib.sha256(), [], 0
    with open(path, "rb") as f:
        while b := f.read(PART):
            whole.update(b)
            parts.append(hashlib.sha256(b).hexdigest())
            size += len(b)
    return size, whole.hexdigest(), parts


def cut(args):
    src = Source(args.build)
    if args.level > src.highest:
        sys.exit(f"the source goes to level {src.highest} only")
    end, began = first(args.level + 1), time.time()
    todo = list(src.entries(end))
    # An entry's run may go on past the last level kept.
    todo = [(i, off, size, min(run, end - i)) for i, off, size, run in todo]
    stop = max(off + size for _, off, size, _ in todo)
    entries, at, done, pieces = [], {}, 0, 0
    os.makedirs(args.out, exist_ok=True)
    with tempfile.TemporaryFile(dir=args.out) as data:
        same = {}  # an original piece used again (open sea): its cut copy
        for n, (i, off, size, run) in enumerate(todo):
            if off in same:
                key = same[off]
            else:
                b = src.piece(off, size, stop)
                c = cut_piece(unpack(b) if src.piece_packing == 2 else b)
                key = None
                if c:
                    g = pack(c)
                    key = hashlib.sha256(g).digest()
                    if key not in at:
                        at[key] = (done, len(g))
                        data.write(g)
                        done += len(g)
                same[off] = key
            if n % 5000 == 0:
                print(f"{n}/{len(todo)} pieces, {done / 1e6:.1f} MB, {time.time() - began:.0f} s", file=sys.stderr)
            if key is None:
                continue  # nothing we draw: left out, the server draws open sea
            pieces += run
            o, size = at[key]
            if entries and entries[-1][0] + entries[-1][3] == i and entries[-1][1] == o:
                entries[-1][3] += run
            else:
                entries.append([i, o, size, run])
        root, leaves = write_index(entries), b""
        if len(root) > 16384 - 127:
            top = []
            for j in range(0, len(entries), LEAF):
                x = write_index(entries[j : j + LEAF])
                top.append([entries[j][0], len(leaves), len(x), 0])
                leaves += x
            root = write_index(top)
        if len(root) > 16384 - 127:
            sys.exit("the index doesn't fit: make LEAF larger")
        about = {
            "name": "Starbase world map",
            "description": "Cut from a Protomaps basemap build of OpenStreetMap data for Starbase's Photos",
            "attribution": f'<a href="https://www.openstreetmap.org/copyright">{CREDIT}</a>',
            "license": LICENSE,
            "license_url": "https://opendatacommons.org/licenses/odbl/1-0/",
            "source": os.path.basename(args.build),
            "version": args.version,
            "starbase_format": FORMAT,
            "vector_layers": [{"id": x, "fields": {}} for x in ("earth", "landuse", "water", "boundaries", "roads", "places")],
        }
        meta = pack(json.dumps(about, sort_keys=True).encode())
        root_at = 127
        meta_at = root_at + len(root)
        leaf_at = meta_at + len(meta)
        data_at = leaf_at + len(leaves)
        head = b"PMTiles\x03" + struct.pack(
            "<11Q", root_at, len(root), meta_at, len(meta), leaf_at, len(leaves), data_at, done, pieces, len(entries), len(at)
        )
        head += bytes([1, 2, 2, 1, 0, args.level]) + struct.pack("<4i", -1800000000, -850511290, 1800000000, 850511290)
        head += bytes([0]) + struct.pack("<2i", 0, 0)
        assert len(head) == 127
        tmp = os.path.join(args.out, f"world-{args.level}.part")
        with open(tmp, "wb") as f:
            f.write(head + root + meta + leaves)
            data.seek(0)
            while b := data.read(1 << 20):
                f.write(b)
    size, whole, _ = digest(tmp)
    if size > MOST:
        sys.exit(f"{tmp}: {size} bytes is more than a release takes ({MOST})")
    path = os.path.join(args.out, f"world-{args.level}-{args.version}-{whole[:8]}.pmtiles")
    os.replace(tmp, path)
    print(f"{path}\n{size} bytes, sha256 {whole}, {pieces} pieces, {len(at)} different, index {len(root)} + {len(leaves)}; {src.asked} bytes fetched")


def check(paths):
    for path in paths:
        q = Source(path)
        n = kinds = last = 0
        seen = {}
        for i, off, size, run in q.entries(1 << 62):
            if i < last:
                sys.exit(f"{path}: piece {i} is listed out of order")
            last = i + run
            if off + size > q.data_len:
                sys.exit(f"{path}: piece {i} lies outside the file")
            if off not in seen:
                b = unpack(q.piece(off, size, q.data_len))
                # Cutting twice changes nothing: everything in here is what `keep` keeps.
                if not b or cut_piece(b, ours=True) != b:
                    sys.exit(f"{path}: piece {i} holds something it shouldn't")
                seen[off] = len(b)
            n += run
        if last > first(q.highest + 1):
            sys.exit(f"{path}: pieces past level {q.highest}")
        kinds = len(seen)
        print(f"{path}: {n} pieces, {kinds} different, largest unpacked {max(seen.values())} bytes: good")


def listing(args):
    """Adds the files to maps.json as the current version; the older versions stay in it."""
    have = json.load(open(args.json)) if os.path.exists(args.json) else {"format": 1, "maps": []}
    new = []
    for path in args.files:
        q, name = Source(path), os.path.basename(path)
        size, whole, parts = digest(path)
        about = json.loads(unpack(q.get(q.meta_at, q.meta_len)))
        if name != f"world-{q.highest}-{args.version}-{whole[:8]}.pmtiles" or about["version"] != args.version:
            sys.exit(f"{path}: the name doesn't fit version {args.version} and checksum {whole[:8]}")
        new.append(
            {
                "file": name,
                "format": about["starbase_format"],
                "level": q.highest,
                "name": NAMES[q.highest],
                "version": args.version,
                "release": f"map-{args.version}",
                "current": True,
                "bytes": size,
                "sha256": whole,
                "part_bytes": PART,
                "parts": parts,
            }
        )
    old = [m for m in have["maps"] if m["file"] not in {n["file"] for n in new}]
    for m in old:
        m["current"] = m["current"] and m["level"] not in {n["level"] for n in new}
    have["maps"] = sorted(old + new, key=lambda m: (m["version"], m["level"]))
    with open(args.json, "w") as f:
        f.write(json.dumps(have, indent=2, ensure_ascii=False) + "\n")
    print(f"{args.json}: {len(have['maps'])} maps, {len(new)} new")


def self_test():
    """A tiny made-up source, cut twice: the same bytes, and only what `keep` keeps."""

    def feature(shape, tags, points):
        geo = b"".join(vi(x) for x in points)
        return ld(2, ld(2, b"".join(vi(t) for t in tags)) + b"\x18" + vi(shape) + ld(4, geo))

    def layer(name, keys, vals, feats):
        return ld(3, b"\x78\x02" + ld(1, name.encode()) + b"".join(feats) + b"".join(ld(3, k.encode()) for k in keys) + b"".join(ld(4, ld(1, v.encode())) for v in vals) + b"\x28\x80\x20")

    line = [9, 2, 2, 10, 20, 20]
    town = layer("places", ["kind", "name", "name:en", "name:de"], ["locality", "Köln", "Cologne", "neighbourhood"], [feature(1, [0, 0, 1, 1, 2, 2, 3, 1], [9, 2, 2]), feature(1, [0, 3, 1, 1], [9, 2, 2])])
    piece = town + layer("roads", ["kind"], ["highway", "path"], [feature(2, [0, 0], line), feature(2, [0, 1], line)]) + layer("buildings", ["kind"], ["building"], [feature(3, [0, 0], line)]) + layer("water", ["kind"], ["river", "stream"], [feature(2, [0, 0], line), feature(2, [0, 1], line)])
    got = cut_piece(piece)
    assert b"Cologne" in got and "Köln".encode() in got and b"highway" in got
    assert b"name:de" not in got and b"path" not in got and b"building" not in got and b"neighbourhood" not in got
    assert got.count(b"water") == 1 and b"river" not in got and b"stream" not in got, "a river is a line in the water, no more"
    assert cut_piece(got, ours=True) == got, "cutting twice changes nothing"
    assert cut_piece(piece + piece, ours=True) != piece, "a source is no cut map"
    only_buildings = layer("buildings", ["kind"], ["building"], [feature(3, [0, 0], line)])
    with tempfile.TemporaryDirectory() as d:
        a, b = pack(piece), pack(only_buildings)
        # Level 0: the piece; level 1: nothing we keep, twice the piece again, one more; level 2: too deep.
        index = write_index([[0, 0, len(a), 1], [1, len(a), len(b), 1], [2, 0, len(a), 2], [4, len(a), len(b), 9]])
        meta = pack(b"{}")
        head = b"PMTiles\x03" + struct.pack("<11Q", 127, len(index), 127 + len(index), len(meta), 0, 0, 127 + len(index) + len(meta), len(a + b), 13, 4, 2)
        head += bytes([1, 2, 2, 1, 0, 2]) + bytes(25)
        src = os.path.join(d, "source.pmtiles")
        with open(src, "wb") as f:
            f.write(head + index + meta + a + b)
        made = []
        for out in ("one", "two"):
            cut(argparse.Namespace(build=src, level=1, version="2026-01", out=os.path.join(d, out)))
            (name,) = os.listdir(os.path.join(d, out))
            made.append((name, open(os.path.join(d, out, name), "rb").read()))
        assert made[0] == made[1], "the same input gives the same bytes"
        path = os.path.join(d, "one", made[0][0])
        check([path])
        q = Source(path)
        assert [(e[0], e[3]) for e in q.entries(99)] == [(0, 1), (2, 2)], "empty pieces are left out"
        js = os.path.join(d, "maps.json")
        NAMES[1] = "Test"
        listing(argparse.Namespace(json=js, version="2026-01", files=[path]))
        m = json.load(open(js))["maps"][0]
        assert m["bytes"] == len(made[0][1]) and m["sha256"] == hashlib.sha256(made[0][1]).hexdigest() and m["parts"] == [m["sha256"]]
    print("self-test: good")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    s = p.add_subparsers(dest="do", required=True)
    c = s.add_parser("cut")
    c.add_argument("--build", required=True)
    c.add_argument("--level", type=int, required=True, choices=range(1, 14))
    c.add_argument("--version", required=True)
    c.add_argument("--out", required=True)
    ls = s.add_parser("list")
    ls.add_argument("--version", required=True)
    ls.add_argument("--json", default=os.path.join(HERE, "../map/maps.json"))
    ls.add_argument("files", nargs="+")
    k = s.add_parser("check")
    k.add_argument("files", nargs="+")
    s.add_parser("self-test")
    a = p.parse_args()
    if a.do == "cut":
        cut(a)
    elif a.do == "list":
        listing(a)
    elif a.do == "check":
        check(a.files)
    else:
        self_test()


if __name__ == "__main__":
    main()
