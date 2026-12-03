#!/usr/bin/env bash
# Last updated: 2026-12-03T00:00:00Z
# Card 196 real input, the whole run: seed, copy, damage the index, restart, check in Chromium + Firefox, then damage
# the index AND every copy, restart, check again. Needs a test server up (starsheets-testserver.sh up, FEATURES=ml).
# Usage: card196-index-repair.sh URL TESTN PICS_DIR   (PICS_DIR: 3+ portrait .jpg files with faces)
# CT105 is reached as root over the Proxmox host (PVE env, default root@ the host from ~/.ssh/config name "pve").
set -u
URL=$1; N=$2; PICS=$3; PVE=${PVE:-root@pve}; D=$(cd "$(dirname "$0")" && pwd)
PY=${PY:-$HOME/.cache/starbase-venv/bin/python}; ST=${STATE:-$HOME/.cache/card196-state.json}
ct() { ssh "$PVE" "pct exec 105 -- bash -c '$1'"; }
idx() { ct "docker exec sstest$N find / -xdev -name index.sqlite -path \"*\" 2>/dev/null | grep -v proc | head -1"; }
$PY "$D/seed.py" --url "$URL" --user ada --password adapassword --set dates >/dev/null || { echo "FAIL seed dates"; exit 1; }
$PY "$D/card196-index-repair-input.py" seed "$URL" "$ST" --pics "$PICS" || { echo "FAIL seed"; exit 1; }
I=$(idx); [ -n "$I" ] || { echo "FAIL no index.sqlite in the container"; exit 1; }
C=$(dirname "$I"); sleep 5
ct "docker exec sstest$N ls -la $C | grep good; docker logs sstest$N 2>&1 | grep -i \"index copy\" | tail -2"
ct "docker exec sstest$N test -s $C/index.good-1.sqlite" || { echo "FAIL no index.good-1.sqlite after backup/run"; exit 1; }
damage() { ct "docker stop sstest$N >/dev/null; mkdir -p /root/c196; for f in $1; do docker cp sstest$N:$C/\$f /root/c196/\$f && dd if=/dev/urandom of=/root/c196/\$f bs=4096 seek=2 count=1 conv=notrunc 2>/dev/null && docker cp /root/c196/\$f sstest$N:$C/\$f && echo damaged \$f; done; rm -rf /root/c196; docker start sstest$N >/dev/null"; }
damage "index.sqlite"
for i in $(seq 60); do curl -fs -o /dev/null "$URL/" && break; sleep 2; done; sleep 8
ct "docker logs sstest$N 2>&1 | grep -i -E \"damaged|repaired\" | tail -3"
rc=0
for b in chromium firefox; do $PY "$D/card196-index-repair-input.py" check "$URL" "$ST" --browser $b || rc=1; done
damage "index.sqlite index.good-1.sqlite index.good-2.sqlite"
for i in $(seq 60); do curl -fs -o /dev/null "$URL/" && break; sleep 2; done; sleep 8
ct "docker ps --filter name=sstest$N --format \"{{.Status}}\"; docker logs sstest$N 2>&1 | grep -i -E \"damaged|repaired|panick\" | tail -3"
for b in chromium firefox; do $PY "$D/card196-index-repair-input.py" fresh "$URL" --browser $b || rc=1; done
echo "rc=$rc"; exit $rc
