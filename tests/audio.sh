# Compares the sound of every control with the real Strudel:  bash audio.sh REKODO_FOLDER [line numbers…]
H=$(realpath $1); F=$H/tests/audio.txt; shift; K=$(cd "$(dirname "$0")"; pwd); D=${*:-$(seq $(wc -l < $F))}; export K F H; mkdir -p /tmp/audio
render() { echo $* | tr ' ' '\n' | xargs -P 4 -I{} bash -c 'i={}; rm -f /tmp/audio/$i.*; cd $K; timeout 60 bun audio.mjs $F $i 2>&1 | grep "^[0-9]\+ "; [ -f /tmp/audio/$i.strudel.wav ] || echo "$i Strudel made no sound"; cd $H; sed -n "${i}p" $F | sed "s/^[^|]*| //" > /tmp/audio/$i.js; timeout 60 target/release/rekodo /tmp/audio/$i.js /tmp/audio/$i.rekodo.wav --bars 2 2>&1 | grep -v " bars, \|^downloading" | sed "s/^/$i /"; rm -rf cache/$i.rekodo.wav'; }
render $D; cd $H; o=$(python3 tests/compare_audio.py --lines $F $D)
# Strudel's own sound is not the same in every run (bmod, for example), so lines that differ get two more tries. A real difference stays
for k in 1 2; do
  bad=$(echo "$o" | sed -n 's/.*lines pass, failed: //p'); [ -n "$bad" ] || break
  echo "trying again: $bad"; (render $bad); good=$(python3 tests/compare_audio.py --lines $F $bad | awk '$2 == "ok" { print $1 }')
  for i in $good; do bad=$(echo " $bad " | sed "s/ $i / /; s/^ *//; s/ *$//"); o=$(echo "$o" | sed "s/^\( *$i\)  FAIL/\1  ok, on another try/"); done
  n=$(echo $D | wc -w); o=$(echo "$o" | sed '$d'; echo "$((n - $(echo $bad | wc -w))) of $n lines pass${bad:+, failed: $bad}")
done
echo "$o"
