# Does an incremental render sound the same as a full one?  bash incremental.sh REKODO_FOLDER
cd $1; T=$(mktemp -d); R=${REKODO:-target/release/rekodo}; rm -rf cache/incremental_a.wav cache/incremental_b.wav
cat > $T/1.js <<'K'
setcps(.5)
stack(
  s("bd*4").bank("RolandTR909").duck("2:3").duckattack(.2).duckdepth(.6),
  note("c2*8").s("sawtooth").lpf(500).lpenv(2).lpdecay(.1).orbit(2).room(.3).roomsize("<1 2>"),
  s("sd ~ hh oh").bank("RolandTR909").cut(1).delay("<.5:.1:.5 .4:.2:.6>").orbit(3),
  note("c4 e4 g4 c5").s("wt_digital").wt("0 .3 .6 .9").djf("<.3 .7>").orbit(4),
  note("c1*2").s("sine").bus(1).dry(0),
  note("c3 g3").s("pulse").pw("<.2 .4>").lpf(900).bmod({bus:1,control:"lpf",depth:.5}).orbit(5),
  note("a3 c4").s("triangle").FX(delay(.4).delaytime(.1), crush(6)).FXrelease(1).pan("<.2 .8>").orbit(5)
).fast(1)
K
sed 's/duckdepth(.6)/duckdepth(.9)/; s/sd ~ hh oh/sd hh ~ oh/; s/lpf(500)/lpf("<500 700>")/; s/<.3 .7>/<.3 .4>/; s/roomsize("<1 2>")/roomsize("<1 3>")/; s/c1\*2/c1 e1/; s/g4 c5/g4 b4/' $T/1.js > $T/2.js
$R $T/1.js $T/incremental_a.wav --bars 8 2>&1 | tail -1; $R $T/2.js $T/incremental_a.wav --bars 8 2>&1 | tail -1; $R $T/2.js $T/incremental_b.wav --bars 8 2>&1 | tail -1
python3 -c "
import sys;sys.path.insert(0,'tests')
from compare_audio import *
a,b=read('$T/incremental_a.wav'),read('$T/incremental_b.wav');d=db(abs(a-b).max()+1e-9);print('largest difference %.1f dB'%d,'pass' if d<-90 else 'FAIL')"
# The same, when the bars around the playhead come first (--range) and the reverb changes along the way
cat > $T/3.js <<'K'
setcps(112/60/4)
stack(note("a4 g4 ~ f4 d4 ~ c4 d4").s("sawtooth").lpf(900).release(.4).room(.4).roomsize(3), note("~ ~ ~ [a3 ~] ~ ~ ~ ~").s("triangle").room(.6).roomsize("<3 4>").delay(.4).delaytime("<.2 .3>"))
K
sed 's/room(.4)/room(.3)/' $T/3.js > $T/4.js; rm -rf cache/incremental_a.wav cache/incremental_b.wav
$R $T/3.js $T/incremental_a.wav --bars 12 2>/dev/null; for r in 3:1 7:2 ''; do $R $T/4.js $T/incremental_a.wav --bars 12 ${r:+--range $r} 2>&1 | tail -1; done; $R $T/4.js $T/incremental_b.wav --bars 12 2>/dev/null
python3 -c "
import sys;sys.path.insert(0,'tests')
from compare_audio import *
a,b=read('$T/incremental_a.wav'),read('$T/incremental_b.wav');d=db(abs(a-b).max()+1e-9);print('in steps: largest difference %.1f dB'%d,'pass' if d<-90 else 'FAIL')"
# The song ends when nothing rings any more, so its length changes with the notes. Longer, shorter, longer again, and with a fixed tail in between
cat > $T/9.js <<'K'
note("c4 e4 g4 c5").s("sawtooth").gain(.3).release(.1).delay("<0 .4>").delaytime(.3).delayfeedback(.6)
K
sed 's/$/.room(.5).roomsize(7)/' $T/9.js > $T/10.js; sed 's/gain(.3)/gain("<.3!7 .2>")/' $T/10.js > $T/11.js; rm -rf cache/incremental_a.wav cache/incremental_b.wav
for x in 9 "10 --range 6:2" 10 9 "10 --tail 1" 9 11; do set -- $x; $R $T/$1.js $T/incremental_a.wav --bars 8 $2 $3 2>/dev/null; done; $R $T/11.js $T/incremental_b.wav --bars 8 2>/dev/null
$R $T/9.js $T/short.wav --bars 8 2>/dev/null; $R $T/10.js $T/short.wav --bars 8 2>/dev/null; $R $T/9.js $T/short.wav --bars 8 2>/dev/null; rm -rf cache/short.wav; $R $T/9.js $T/short_b.wav --bars 8 2>/dev/null; rm -rf cache/short_b.wav
python3 -c "
import sys;sys.path.insert(0,'tests')
from compare_audio import *
a,b,c,e=[read('$T/%s.wav'%x) for x in ('incremental_a','incremental_b','short','short_b')]
d=db(max(abs(a-b).max(),abs(c-e).max())+1e-9) if (len(a),len(c))==(len(b),len(e)) else 0;k=len(a)/48000
print('with other tails: %.1f s and %.1f s, largest difference %.1f dB'%(k,len(c)/48000,d),'pass' if d<-90 and k>len(c)/48000+2 and db(abs(a[-4800:]).max()+1e-9)<-85 else 'FAIL')"
# After the first bars, a change further on: they are ready, so the rest of the song must not hold them up. With the whole song there, the change is done in one go
echo 'setcps(1)
note("c4 e4 g4 c5 c4 e4 g4 c5").s("<sine!4 triangle!8>").gain(.3)' > $T/5.js; sed 's/triangle/sawtooth/' $T/5.js > $T/6.js; sed 's/<sine!4 triangle!8>/<sine!11 sawtooth>/' $T/5.js > $T/7.js; sed 's/<.*>/sine/' $T/5.js > $T/8.js; rm -rf cache/incremental_a.wav
for x in "5 --range 0:4" "6 --range 0:4" "8" "7 --range 0:4"; do set -- $x; $R $T/$1.js $T/incremental_a.wav --bars 12 $2 $3 2>&1 | tail -1 | grep -o '[0-9]* rendered\(, [0-9]* left\)*'; done | tr '\n' ';' | grep -q '^32 rendered, 64 left;0 rendered, 64 left;64 rendered;16 rendered;$' && echo 'a change further on: pass' || echo 'a change further on: FAIL'
# Can the cache end up with the wrong sound? After each of these, the mix has to be like a new one
R=$(realpath $R); H=$PWD; cd $T
same() { python3 -c "
import sys;sys.path.insert(0,'$H/tests')
from compare_audio import *
a,b=read('$2'),read('$3');d=db(abs(a-b).max()+1e-9);print('$1: largest difference %.1f dB'%d,'pass' if d<-90 else 'FAIL')"; }
B='note("c4*4").s("sine").gain(.3)'; echo "$B" > plain.js; $R plain.js plain.wav 2>/dev/null
for x in 'distort(1e9)' 'gain(1e6)' 'gain(1e39)'; do echo "stack($B, note(\"c3\").s(\"sawtooth\").$x)" > loud.js; $R loud.js loud.wav 2>/dev/null; $R plain.js loud.wav 2>/dev/null; same "after $x is gone" loud.wav plain.wav; done
ffmpeg -v error -y -f lavfi -i sine=440:d=1 k.wav; echo "samples({ k: 'k.wav' }); stack(s('k'), $B)" > sample.js
$R sample.js gone.wav 2>/dev/null; rm -rf cache/decoded; $R plain.js gone.wav 2>/dev/null; same 'a recording that is no longer in the cache' gone.wav plain.wav
# stopped at many different moments, also while the mix is being written
printf 'const bars = 200\nnote("c4 e4 g4 c5").s("sawtooth").gain(.3)\n' > long.js; sed 's/c5/b4/' long.js > long2.js; $R long2.js long2.wav 2>/dev/null; $R long.js stop.wav 2>/dev/null; cp -r cache/stop.wav kept; ok=0
for i in $(seq 1 30); do rm -rf cache/stop.wav; cp -r kept cache/stop.wav; $R long2.js stop.wav 2>/dev/null & p=$!; sleep $(printf '0.%02d' $i); { kill -9 $p; wait $p; } 2>/dev/null; $R long2.js stop.wav 2>/dev/null; same stopped stop.wav long2.wav | grep -q pass && ok=$((ok+1)); done 2>/dev/null
[ $ok = 30 ] && echo 'stopped halfway, 30 times: pass' || echo "stopped halfway: FAIL, only $ok of 30 are right"
cd $H; rm -rf cache/incremental_a.wav cache/incremental_b.wav "$T"
