#!/usr/bin/env bash
# Fetches the world map that goes into the Docker images (card 45) and checks it byte for byte.
#   starsheets/scripts/fetch-map.sh DIR              into DIR, from this project's releases
#   starsheets/scripts/fetch-map.sh DIR --from DIR2  from a folder (a map you cut yourself)
#   starsheets/scripts/fetch-map.sh --image ROOT [--from DIR2]  into ROOT/usr/share/starbase/map, for `COPY ROOT/ /`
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
  chmod 644 "$dir"/*; chmod 755 "$dir"
  touch -d "$version-01T00:00:00Z" "$dir"/* "$dir"
  when=$version-01T00:00:00Z
  echo "fetch-map: $file, $bytes bytes, checksum right"
}

# The map with all the folders above it, always with the same times and rights: only then has the
# image's map layer the same checksum in every release, and nobody downloads it again. (Folders that
# Docker makes itself get the time of the build.)
image() { # ROOT [FROM]
  local root=$1
  [ ! -e "$root" ] || die "$root exists already"
  fetch "$root/usr/share/starbase/map" "${2:-}"
  find "$root" -type d -exec chmod 755 {} +
  find "$root" -exec touch -d "$when" {} +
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
  MAPS_JSON="$t/maps.json" "$0" --image "$t/root" --from "$t/src" > /dev/null
  [ "$(find "$t/root" -printf '%TY-%Tm-%Td %m\n' | sort -u | tr '\n' ' ')" = "2026-12-01 644 2026-12-01 755 " ] || { echo "self-test FAILED: a folder's time or rights aren't fixed"; exit 1; }
  one 6 "$sha"; run | grep -q "has 5 bytes" && [ ! -e "$t/out/m.pmtiles" ] || { echo "self-test FAILED: a wrong size was taken"; exit 1; }
  one 5 "${sha/[0-9]/x}"; run | grep -q "has checksum" && [ ! -e "$t/out/m.pmtiles" ] || { echo "self-test FAILED: a wrong checksum was taken"; exit 1; }
  one 5 "$sha"; rm "$t/src/m.pmtiles"; run | grep -q "isn't in" || { echo "self-test FAILED: a missing map was taken"; exit 1; }
  echo "fetch-map: self-test ok"
}

case "${1:-}" in
  --self-test) self_test ;;
  --published) published ;;
  --image) case "${3:-}" in --from) image "${2:?a folder}" "${4:?a folder}" ;; "") image "${2:?a folder}" ;; *) die "unknown: $3" ;; esac ;;
  "" | -*) sed -n '2,9p' "$0"; exit 2 ;;
  *) case "${2:-}" in --from) fetch "$1" "${3:?a folder}" ;; "") fetch "$1" ;; *) die "unknown: $2" ;; esac ;;
esac
