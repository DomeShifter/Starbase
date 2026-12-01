# Run ON the build box (as root) for test server N=28: makes ada/starbase-mounts/Media a real same-filesystem bind mount
# holding Images/Avatars \& Profile Pics (30 jpgs), granted via mounts.json. Edit sstest28 for another N.
set -e
d=/srv/build/testdata/sstest28/data
S="$d/_src/Media/Images/Avatars & Profile Pics"
mkdir -p "$S" "$d/ada/starbase-mounts/Media"
python3 - "$S" <<'PY' || echo NOPY
import sys,struct,zlib,os
PY
command -v convert >/dev/null && for i in $(seq 1 30); do convert -size 64x48 "xc:rgb($((i*8)),$((200-i*5)),$((i*3)))" "$S/av$i.jpg"; done || echo NOCONVERT
ls "$S" | wc -l
python3 - <<PY
import json
p="$d/.starsheets/people/ada.json"; j=json.load(open(p)); j["mount_account"]="0123456789abcdef0123456789abcdef"; json.dump(j,open(p,"w"))
json.dump({"0123456789abcdef0123456789abcdef":{"Media":"ada/starbase-mounts/Media"}},open("$d/.starsheets/mounts.json","w"))
PY
chown -R --reference=$d/ada "$d/_src" "$d/ada/starbase-mounts" "$d/.starsheets/mounts.json"
docker restart sstest28 >/dev/null; sleep 3
pid=$(docker inspect -f '{{.State.Pid}}' sstest28)
nsenter -t $pid -m mount --bind "/data/_src/Media" "/data/ada/starbase-mounts/Media" 2>&1 || nsenter -t $pid -m -- sh -c 'mount --bind /data/_src/Media /data/ada/starbase-mounts/Media'
docker exec sstest28 sh -c 'grep starbase-mounts /proc/self/mountinfo; ls "/data/ada/starbase-mounts/Media/Images/Avatars & Profile Pics" | wc -l'
