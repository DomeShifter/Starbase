#!/bin/bash
# Card 97 real-input chain. Usage: card97_chain.sh <URL> <TESTN>. Seeds every set the scripts need; exit = worst step.
U=${1:?url}; N=${2:?testn}; cd "$(dirname "$0")/.." || exit 1; rc=0
for set in greys sky; do python3 -I testing/seed.py --url "$U" --user ada --password adapassword --set $set 2>&1 | tail -1 || rc=1; done
for s in card97_curve_input card97_colour_mix_input; do for b in chromium firefox; do for z in 1280x720 960x640; do
 [ $s = card97_colour_mix_input ] && [ $z = 960x640 ] && [ "$ONLY" != all ] && continue
 echo "== $s $b $z"
 python3 testing/$s.py "$U" --browser $b --testn $N --size $z > /tmp/c97.$$ 2>&1 || rc=1
 grep -E "^(PASS|FAIL)|SBK|Traceback|Error|ALL PASS|SOME FAIL" /tmp/c97.$$ | cut -c1-220
done; done; done
rm -f /tmp/c97.$$; echo "CHAIN rc=$rc"; exit $rc
