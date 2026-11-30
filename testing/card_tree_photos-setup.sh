#!/usr/bin/env bash
# Run ON the build box (as root): card_tree_photos-setup.sh <N>  (test server sstestN)
# Makes ada/starbase-mounts/Media a real bind mount with pictures: Holiday (4) > Beach (3), Family (2), and one folder
# whose name is 150 characters long (2). Granted via mounts.json. Before `starsheets-testserver.sh down`, run:
#   umount /srv/build/testdata/sstestN/data/ada/starbase-mounts/Media   (a busy mount blocks the teardown).
set -e
n=${1:?test server number}
d=/srv/build/testdata/sstest$n/data
long=$(printf 'LongName%.0s' $(seq 1 19) | cut -c1-150)
mkdir -p "$d/_src/Media/Holiday/Beach" "$d/_src/Media/Family" "$d/_src/Media/$long" "$d/ada/starbase-mounts/Media"
mk() { c=0; for f in "$@"; do c=$((c+1)); convert -size 64x48 "xc:rgb($(( (c*41+${#f}*7)%255 )),$(( (c*83)%255 )),$(( 255-c*30 )))" "$f"; done; }
mk "$d"/_src/Media/Holiday/h{1,2,3,4}.jpg "$d"/_src/Media/Holiday/Beach/b{1,2,3}.jpg "$d"/_src/Media/Family/f{1,2}.jpg "$d/_src/Media/$long"/l{1,2}.jpg
python3 - <<PY
import json
p="$d/.starsheets/people/ada.json"; j=json.load(open(p)); j["mount_account"]="0123456789abcdef0123456789abcdef"; json.dump(j,open(p,"w"))
json.dump({"0123456789abcdef0123456789abcdef":{"Media":"ada/starbase-mounts/Media"}},open("$d/.starsheets/mounts.json","w"))
PY
chown -R --reference=$d/ada "$d/_src" "$d/ada/starbase-mounts" "$d/.starsheets/mounts.json"
docker restart sstest$n >/dev/null; sleep 4
pid=$(docker inspect -f '{{.State.Pid}}' sstest$n)
nsenter -t $pid -m -- sh -c 'mount --bind /data/_src/Media /data/ada/starbase-mounts/Media'
docker exec sstest$n sh -c 'ls /data/ada/starbase-mounts/Media | wc -l'
echo "$long" | wc -c
