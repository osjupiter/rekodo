# Sounds that a score computes are put off until a note needs them (src/lazy.rs). Does every score still sound the same as when they are computed right away?  bash lazy.sh REKODO_FOLDER
cd $1; R=$(realpath ${REKODO:-target/release/rekodo}); C=$PWD/tests; T=$(mktemp -d); cd $T; mkdir a b c
# Each line is one score: name | the number of sounds that are never computed | code. `wav` turns samples into an address, `tone` computes some
cat > head.js <<'K'
const bars = 4
const wav = x => { const n = x.length, v = new DataView(new ArrayBuffer(44 + n * 2)); const str = (o, s) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)))
  str(0, 'RIFF'); v.setUint32(4, 36 + n * 2, true); str(8, 'WAVEfmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, 48000, true); v.setUint32(28, 96000, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); str(36, 'data'); v.setUint32(40, n * 2, true)
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, x[i] * 30000, true); return URL.createObjectURL(new Blob([v.buffer], { type: 'audio/wav' })) }
const tone = (f, g = .8) => { const o = new Float32Array(12000); for (let i = 0; i < o.length; i++) o[i] = Math.sin(i * f * Math.PI / 24000) * g * (1 - i / o.length); return o }
K
cat > list <<'K'
nested calls | 1 | samples({ a: wav(tone(440)), b: wav(tone(660)), c: wav(tone(550)) }); s("a b a b")
a function that computes and returns | 1 | const make = f => { const o = tone(f); for (let i = 0; i < 100; i++) o[i] *= i / 100; return wav(o) }; samples({ a: make(440), b: make(220) }); s("a*4")
the address in a variable | 1 | const make = f => { const url = wav(tone(f)); return url }; samples({ a: make(440), b: make(220) }); s("a*4")
a long list | 14 | samples(Object.fromEntries(Array.from({ length: 16 }, (_, i) => ['k' + i, wav(tone(200 + i * 50))]))); s("k3 k15")
a table that changes later | 0 | const t = [440, 660], make = i => wav(tone(t[i])); samples({ a: make(0), b: make(1) }); t[0] = 880; s("a b")
a variable that changes later | 0 | let f = 440; const make = g => wav(tone(f, g)); samples({ a: make(.5) }); f = 220; samples({ b: make(.5) }); s("a b")
an object that changes later | 0 | const o = { f: 440 }, make = o => wav(tone(o.f)); samples({ a: make(o) }); o.f = 220; samples({ b: make(o) }); s("a b")
a function that counts | 1 | let n = 0; const make = f => { n += 1; return wav(tone(f)) }; samples({ a: make(440), b: make(660) }); s("a*2").gain(n / 4)
a function that writes into an outer list | 1 | const l = [], make = f => { l.push(f); return wav(tone(f)) }; samples({ a: make(440), b: make(660) }); s("a*2").gain(l.length / 4)
writing into an outer list by another name | 0 | const l = [[0]], make = f => { const [x] = l; x[0] += 1; const o = tone(f); return wav(o) }; samples({ a: make(440), b: make(660) }); s("a*2").gain(l[0][0] / 4)
an outer list given to a function that writes | 0 | const l = [0], add = x => { x[0] += 1 }, make = f => { add(l); const o = tone(f); return wav(o) }; samples({ a: make(440), b: make(660) }); s("a*2").gain(l[0] / 4)
an outer list that is only read | 1 | const l = [440, 660], make = i => { const o = tone(l[i]); for (let k = 0; k < 100; k++) o[k] *= l.length / 4; return wav(o) }; samples({ a: make(0), b: make(1) }); s("a*2")
random numbers | 0 | const make = f => { const o = tone(f); for (let i = 0; i < o.length; i++) o[i] += Math.random() * .1; return wav(o) }; samples({ a: make(440), b: make(660) }); s("a b").gain(Math.random())
kept in a table | 1 | const kept = {}, make = f => kept[f] ??= wav(tone(f)); samples({ a: make(440), b: make(660), c: make(440) }); s("a c")
an error that is caught | 0 | const make = f => { if (f > 500) throw new Error('too high'); return wav(tone(f)) }; let g = .3; samples({ a: make(440) }); try { samples({ b: make(660) }) } catch (e) { g = .9; samples({ b: make(220) }) } s("a b").gain(g)
an error that is caught, in a sound that no note uses | 0 | const make = f => { if (f > 500) throw new Error('too high'); return wav(tone(f)) }; let g = .3; samples({ a: make(440) }); try { samples({ b: make(660) }) } catch (e) { g = .9 } s("a a").gain(g)
a globalThis name that changes later | 0 | globalThis.level = .3; const make = f => wav(tone(f, level)); samples({ a: make(440) }); globalThis.level = .9; s("a*2")
made twice | 0 | const make = f => wav(tone(f)); samples({ a: make(440), b: make(440) }); s("a b")
K
n=0; while IFS='|' read -r name saved code; do n=$((n+1)); { cat head.js; echo "$code"; } > $n.js; (
  for d in a b c; do mkdir -p $d/$n; cp $n.js $d/$n/1.js; done
  (cd a/$n; $R 1.js 1.wav > log 2>&1); (cd b/$n; REKODO_EAGER=1 $R 1.js 1.wav > log 2>&1); (cd c/$n; for r in 0:1 1:2 ''; do $R 1.js 1.wav ${r:+--range $r} >> log 2>&1; done)
  k=$(($(ls b/$n/cache/downloads | wc -l) - $(ls a/$n/cache/downloads | wc -l)))
  python3 -c "
import sys;sys.path.insert(0,'$C')
from compare_audio import *
a,b,c=[read(x+'/$n/1.wav') for x in 'abc'];d,e=[db(abs(x-b).max()+1e-9) for x in (a,c)];print(('pass' if d<-90 and e<-90 and rms(b)>1e-3 and $k==$saved else 'FAIL')+' lazy: $name: differs by %.0f dB, in steps by %.0f dB, $k of the sounds left out'%(d,e))" || { echo "FAIL lazy: $name"; tail -3 [abc]/$n/log; }) > $n.out 2>&1 & done < list; wait; cat *.out; rm -rf "$T"
