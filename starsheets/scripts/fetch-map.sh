#!/usr/bin/env bash
# Fetches the world map that goes into the Docker images (card 45) and checks it byte for byte.
#   starsheets/scripts/fetch-map.sh DIR              into DIR, from this project's releases
#   starsheets/scripts/fetch-map.sh DIR --from DIR2  from a folder (a map you cut yourself)
#   starsheets/scripts/fetch-map.sh --published      only asks whether the listed files can be had
#   starsheets/scripts/fetch-map.sh --self-test
# Which file, how large and which checksum: starsheets/map/maps.json, the one place that says so.
# A missing or wrong file stops the build: an image without its map would look fine and lack a page.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
list=${MAPS_JSON:-$here/map/maps.json}
base=https://github.com/DomeShifter/Starbase/releases/download
# The level every installation gets.
level=6

die() { echo "fetch-map: $*" >&2; exit 1; }

# rows FILTER: release, file, bytes, sha256, version of each listed map that fits
rows() {
  python3 -I - "$list" "$1" <<'PY'
import json, sys
for m in json.load(open(sys.argv[1], encoding="utf-8"))["maps"]:
    if sys.argv[2] == "all" or (m["current"] and m["level"] == int(sys.argv[2])):
        print(m["release"], m["file"], m["bytes"], m["sha256"], m["version"])
PY
}

fetch() { # DIR [FROM]
  local dir=$1 from=${2:-} found release file bytes sha version
  found=$(rows "$level") || die "can't read $list"
  [ "$(printf '%s\n' "$found" | grep -c .)" = 1 ] || die "$list must have one current map of level $level"
  read -r release file bytes sha version <<<"$found"
  mkdir -p "$dir"
  if [ -n "$from" ]; then
    cp "$from/$file" "$dir/$file" || die "$file isn't in $from"
  else
    curl -fsSL --retry 3 --retry-delay 5 --max-filesize "$bytes" -o "$dir/$file" "$base/$release/$file" ||
      die "the map $file can't be fetched from release $release: publish it there first, or see starsheets/map/README.txt"
  fi
  local got; got=$(stat -c %s "$dir/$file")
  [ "$got" = "$bytes" ] || { rm -f "$dir/$file"; die "$file has $got bytes, maps.json says $bytes"; }
  got=$(sha256sum "$dir/$file"); got=${got%% *}
  [ "$got" = "$sha" ] || { rm -f "$dir/$file"; die "$file has checksum $got, maps.json says $sha"; }
  [ "$dir" -ef "$here/map" ] || cp "$here/map/README.txt" "$here/map/LICENSE-ODbL-1.0.txt" "$dir/"
  # Always the same times and rights, so that the image's map layer stays the same from one release
  # to the next and nobody downloads it again.
  chmod 644 "$dir"/*; chmod 755 "$dir"
  touch -d "$version-01T00:00:00Z" "$dir"/* "$dir"
  echo "fetch-map: $file, $bytes bytes, checksum right"
}

published() {
  local bad=0 release file bytes sha version code
  while read -r release file bytes sha version; do
    code=$(curl -sIL -o /dev/null -w '%{http_code}' --retry 3 --retry-delay 5 "$base/$release/$file") || true
    if [ "$code" = 200 ]; then echo "ok   $release/$file"; else echo "FAIL $code $release/$file"; bad=1; fi
  done < <(rows all)
  return $bad
}

self_test() {
  t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
  mkdir "$t/src"; printf 'a map' > "$t/src/m.pmtiles"
  one() { # BYTES SHA
    printf '{"format":1,"maps":[{"file":"m.pmtiles","level":6,"version":"2026-12","release":"map-2026-12","current":true,"bytes":%s,"sha256":"%s"}]}' "$1" "$2" > "$t/maps.json"
  }
  local sha; sha=$(sha256sum "$t/src/m.pmtiles"); sha=${sha%% *}
  run() { MAPS_JSON="$t/maps.json" "$0" "$t/out" --from "$t/src" 2>&1 || true; }
  one 5 "$sha"; run | grep -q "checksum right" || { echo "self-test FAILED: a good map was refused"; exit 1; }
  [ "$(stat -c %Y "$t/out/m.pmtiles")" = "$(date -d 2026-12-01T00:00:00Z +%s)" ] || { echo "self-test FAILED: the time isn't fixed"; exit 1; }
  one 6 "$sha"; run | grep -q "has 5 bytes" && [ ! -e "$t/out/m.pmtiles" ] || { echo "self-test FAILED: a wrong size was taken"; exit 1; }
  one 5 "${sha/[0-9]/x}"; run | grep -q "has checksum" && [ ! -e "$t/out/m.pmtiles" ] || { echo "self-test FAILED: a wrong checksum was taken"; exit 1; }
  one 5 "$sha"; rm "$t/src/m.pmtiles"; run | grep -q "isn't in" || { echo "self-test FAILED: a missing map was taken"; exit 1; }
  echo "fetch-map: self-test ok"
}

case "${1:-}" in
  --self-test) self_test ;;
  --published) published ;;
  "" | -*) sed -n '2,8p' "$0"; exit 2 ;;
  *) case "${2:-}" in --from) fetch "$1" "${3:?a folder}" ;; "") fetch "$1" ;; *) die "unknown: $2" ;; esac ;;
esac
