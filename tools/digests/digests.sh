#!/bin/sh
# Checks that single-player still plays the same, tick for tick: a scripted run of all 15
# levels and three recordings, each writing a hash of the game state for every tick.
#
#   sh tools/digests/digests.sh <ts2-viewer.exe> <out folder> [baseline folder]
#
# Make a baseline with a build from before your change, then run it again with your build and
# give the baseline as the third argument. A baseline comes from your own copy of the game, so
# it stays on your machine (target/ and local/ are git-ignored).
if [ $# -lt 2 ]; then
  echo "usage: digests.sh <ts2-viewer.exe> <out folder> [baseline folder]" >&2
  exit 2
fi
export TS2_GAME_DIR="${TS2_GAME_DIR:-C:/Program Files/Disney Interactive/Toy Story 2}"
export V="$1" O="$2" HERE="$(dirname "$0")"
export TS2_SAVE_DIR="$O/saves"
mkdir -p "$O"
export RUN="+KeyW ff:120 +Space ff:10 -Space ff:4 +Space ff:10 -Space ff:60 +KeyD ff:60 -KeyD +Fire ff:40 -Fire ff:100 +KeyE ff:20 -KeyE ff:100 +KeyA ff:90 -KeyA +Space ff:12 -Space ff:8 +KeyE ff:4 -KeyE ff:200 -KeyW ff:600"
# Four at a time. A run can fail while closing, after its digest is written (see the known
# issues in docs/developing.md); the comparison is what counts.
printf '%s\n' l1 l2 l3 l4 l5 l6 l7 l8 l9 l10 l11 l12 l13 l14 l15 r1 r7 r15 | xargs -P 4 -I{} sh -c '
  n="{}"
  rm -f "$O/$n.txt"
  case $n in
    r*) script="digest:$O/$n.txt replay:$HERE/$n.ts2in ff:1000" ;;
    *) script="play digest:$O/$n.txt $RUN" ;;
  esac
  "$V" --level "${n#?}" --size 160x120 --shot "$O/$n.png" "$script" > "$O/$n.log" 2>&1 || echo "$n: exited with an error, see $O/$n.log"'
same=0
for f in "$O"/[lr]*.txt; do
  [ -s "$f" ] || continue
  if [ -z "$3" ]; then
    same=$((same + 1))
  elif cmp -s "$f" "$3/$(basename "$f")"; then
    same=$((same + 1))
  else
    echo "$(basename "$f" .txt): DIFFERENT"
  fi
done
if [ -z "$3" ]; then echo "$same of 18 written"; else echo "$same of 18 match"; fi
[ "$same" = 18 ]
