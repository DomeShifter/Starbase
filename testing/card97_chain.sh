#!/bin/bash
# Card 97 real-input chain. Usage: card97_chain.sh <URL> <TESTN>. Every run seeds its own fresh folder
# (no edits leak from one run into the next); exit = worst step.
U=${1:?url}; N=${2:?testn}; cd "$(dirname "$0")/.." || exit 1; rc=0; tag=$(date +%H%M%S)
for s in card97_curve_input card97_colour_mix_input; do for b in chromium firefox; do for z in 1280x720 960x640; do
 [ $s = card97_colour_mix_input ] && [ $z = 960x640 ] && [ "$ONLY" != all ] && continue
 set=greys; [ $s = card97_colour_mix_input ] && set=sky
 echo "== $s $b $z"
 out=$(python3 -I testing/seed.py --url "$U" --user ada --password adapassword --set $set --folder "c97-$set-$b-$z-$tag" 2>&1)
 folder=$(printf '%s\n' "$out" | sed -n "s/.*folder='\([^']*\)'.*/\1/p" | tail -1)
 [ -n "$folder" ] || { echo "FAIL seed $set: $(printf '%s' "$out" | tail -1)"; rc=1; continue; }
 echo "seeded $folder"
 python3 testing/$s.py "$U" --browser $b --testn $N --size $z --folder "$folder" > /tmp/c97.$$ 2>&1 || rc=1
 grep -E "^(PASS|FAIL|DIAG|FOLDER)|SBK|Traceback|Error|ALL PASS|SOME FAIL" /tmp/c97.$$ | cut -c1-260
done; done; done
rm -f /tmp/c97.$$; echo "CHAIN rc=$rc"; exit $rc
