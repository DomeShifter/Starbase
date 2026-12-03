#!/usr/bin/env bash
# Last updated: 2026-12-03T08:04:58Z
# Card 196 real input, the whole run: seed, copy, damage the index, restart, check in Chromium + Firefox, then damage
# the index AND every copy, restart, check again. Needs a test server up (starsheets-testserver.sh up, FEATURES=ml).
# Usage: card196-index-repair.sh URL TESTN PICS_DIR   (PICS_DIR: 3+ portrait .jpg files with faces)
# CT105 is reached as root over the Proxmox host (PVE env, default root@ the host from ~/.ssh/config name "pve").
set -u
URL=$1; N=$2; PICS=$3; PVE=${PVE:-root@pve}; D=$(cd "$(dirname "$0")" && pwd)
PY=${PY:-$HOME/.cache/starbase-venv/bin/python}; ST=${STATE:-$HOME/.cache/card196-state.json}
ct() { ssh "$PVE" "pct exec 105 -- bash -c '$1'"; }
# The live index is the one with the nightly copy next to it (/cache and /data are bind mounts: no -xdev).
idx() { ct "docker exec sstest$N find /cache /data -name index.good-1.sqlite 2>/dev/null | head -1 | sed s/index.good-1.sqlite/index.sqlite/"; }
$PY "$D/seed.py" --url "$URL" --user ada --password adapassword --set dates >/dev/null || { echo "FAIL seed dates"; exit 1; }
$PY "$D/card196-index-repair-input.py" seed "$URL" "$ST" --pics "$PICS" || { echo "FAIL seed"; exit 1; }
sleep 5; I=$(idx); [ -n "$I" ] || { echo "FAIL no index.good-1.sqlite (the index copy) in the container"; exit 1; }
C=$(dirname "$I")
ct "docker exec sstest$N ls -la $C | grep good; docker logs sstest$N 2>&1 | grep -i \"index copy\" | tail -2"
ct "docker exec sstest$N test -s $C/index.good-1.sqlite" || { echo "FAIL no index.good-1.sqlite after backup/run"; exit 1; }
# Browser phases run on CT105 (Playwright lives in /opt/pw there; the page is on localhost, a secure context).
P=${URL##*:}; P=${P%%/*}
ui() { tar -C "$D" -cf - card196-index-repair-input.py -C "$HOME/.claude/tools" starbase_ui.py -C "$(dirname "$ST")" "$(basename "$ST")" | \
  ssh "$PVE" "pct exec 105 -- bash -c 'mkdir -p /root/c196ui && tar -C /root/c196ui -xf - && cd /root/c196ui && \
  BOX=ct105 xvfb-run -a -s \"-screen 0 1600x1000x24\" /opt/pw/bin/python -u card196-index-repair-input.py $1 http://localhost:$P $2 --browser $3 2>&1 | grep -v Gtk-WARNING; exit \${PIPESTATUS[0]}'"; }
damage() { ct "docker stop sstest$N >/dev/null; mkdir -p /root/c196; for f in $1; do case \$f in /*) p=\$f;; *) p=$C/\$f;; esac; docker cp sstest$N:\$p /root/c196/x && dd if=/dev/urandom of=/root/c196/x bs=4096 seek=1 count=16 conv=notrunc 2>/dev/null && docker cp /root/c196/x sstest$N:\$p && echo damaged \$p; done; rm -rf /root/c196; docker start sstest$N >/dev/null"; }
damage "index.sqlite"
for i in $(seq 60); do curl -fs -o /dev/null "$URL/" && break; sleep 2; done; sleep 8
ct "docker logs sstest$N 2>&1 | grep -i -E \"damaged|repaired\" | tail -3"
rc=0
for b in chromium firefox; do ui check $(basename "$ST") $b || rc=1; done
# Every copy: the two beside the index and the one in the data folder (index_copy.rs META_COPY).
damage "index.sqlite index.good-1.sqlite index.good-2.sqlite /data/.starsheets/photos-index-copy.sqlite"
for i in $(seq 60); do curl -fs -o /dev/null "$URL/" && break; sleep 2; done; sleep 8
ct "docker ps --filter name=sstest$N --format \"{{.Status}}\"; docker logs sstest$N 2>&1 | grep -i -E \"damaged|repaired|panick\" | tail -3"
for b in chromium firefox; do ui fresh "" $b || rc=1; done
SH=${SHOTS:-$HOME/.cache/starbase-shots/v196}; mkdir -p "$SH"
ssh "$PVE" "pct exec 105 -- bash -c 'cd /root/c196ui && tar -cf - shots; rm -rf /root/c196ui'" | tar -C "$SH" -xf - && echo "shots in $SH/shots"
echo "rc=$rc"; exit $rc
