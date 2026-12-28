# Compares the sound of every control with the real Strudel:  bash audio.sh REKODO_FOLDER [line numbers…]
H=$(realpath $1); F=$H/tests/audio.txt; shift; K=$(cd "$(dirname "$0")"; pwd); D=${*:-$(seq $(wc -l < $F))}; export K F H; mkdir -p /tmp/audio
echo $D | tr ' ' '\n' | xargs -P 4 -I{} bash -c 'i={}; rm -f /tmp/audio/$i.*; cd $K; timeout 60 bun audio.mjs $F $i 2>&1 | grep "^[0-9]\+ "; [ -f /tmp/audio/$i.strudel.wav ] || echo "$i Strudel made no sound"; cd $H; sed -n "${i}p" $F | sed "s/^[^|]*| //" > /tmp/audio/$i.js; timeout 60 target/release/rekodo /tmp/audio/$i.js /tmp/audio/$i.rekodo.wav --bars 2 2>&1 | grep -v " bars, \|^downloading" | sed "s/^/$i /"; rm -rf cache/$i.rekodo.wav'
cd $H; python3 tests/compare_audio.py --lines $F $D
