// 部分的に直すテスト。つまみを動かすか録音を差し替えると、関係のある音だけ作り直す
setcps(104 / 60 / 4)
const nagasa = 32
samples({ ire: { c4: 'ire.wav' } })

const akarusa = slider(1400, 300, 6000, 10)     // 和音の明るさ (和音ぜんぶ)
const yugami  = slider(.35, 0, 1, .01)          // ベースの歪み (ベースぜんぶ)
const hibiki  = slider(.25, 0, .8, .01)         // 手拍子の響き (手拍子だけ)
const basho   = slider(13, 0, 31, 1)            // 音色を変える小節 (その1小節だけ)
const henna   = slider(6, 1, 12, .1)            // その小節の、変な音の具合

const koko = cat(...Array.from({ length: nagasa }, (_, i) => basho.eq(i)))

// 重い音: 7つ重ねた和音が、ゆっくり開いて長く響く
const wa = note("<[d3,a3,c4,f4] [a#2,f3,a3,d4] [g2,d3,a#3,f4] [a2,e3,c#4,g4]>/2").clip(.98)
  .s("supersaw").unison(7).detune(.22).spread(.8)
  .attack(.3).release(.5).lpf(sine.range(.5, 1).slow(8).mul(akarusa)).lpq(3)
  .phaser(.3).phaserdepth(.5).gain(.24).room(.45).roomsize(5).orbit(2)

const besu = note("<d1 a#0 g1 a0>/2").struct("x ~ ~ x ~ ~ x x").add(note("0 0 0 12 0 0 7 10"))
  .s("sawtooth").lpf(420).lpenv(3).lpdecay(.14).lpq(6).decay(.24).sustain(.35)
  .distort(yugami.mul(2.5)).postgain(.55).orbit(3)

// ここだけ音色が変わる。ほかの小節では鳴らない
const hen = note("d4 ~ f4 [~ a4] ~ c5 a4 ~").s("square").fm(henna).fmh(1.41).decay(.18).sustain(0)
  .lpf(3200).gain(.4).delay(.35).delaytime(.216).delayfeedback(.45).orbit(5).mask(koko)

// 録音の音。ire.wav を差し替えると、この楽器だけ作り直す
const utsu = note("<d4 f4 a4 c5>*2 ~ [a4 ~] <g4 e4>").s("ire").gain(.5).clip(1).release(.25)
  .pan(sine.range(.3, .7).slow(3)).room(.25).roomsize(3).orbit(6).mask("<0!8 1!24>")

const taiko = stack(
  s("bd ~ ~ bd ~ ~ bd ~").gain(.85),
  s("hh*16").gain("[.32 .12 .2 .12]*4").pan(.45),
  s("~ ~ ~ ~ ~ ~ oh ~").gain(.22)
).bank("RolandTR808").orbit(1)
const teuchi = s("~ cp ~ cp").bank("RolandTR808").gain(.6).room(hibiki).roomsize(2.5).orbit(4)

stack(taiko.mask("<0!4 1!28>"), teuchi.mask("<0!4 1!28>"), besu, wa, hen, utsu)
