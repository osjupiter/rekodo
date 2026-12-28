// 小さい例。strudel.cc に貼っても、rekodo でファイルにしても、同じ曲になる
setcps(112 / 60 / 4)
const nagasa = 8

const doramu = stack(
  s("bd ~ ~ bd ~ ~ bd ~").gain(.9),
  s("~ cp").gain(.6),
  s("hh*8").gain("<.25 .15>*8")
).bank("RolandTR808")

const besu = note("<d1 d1 f1 c1>").struct("x ~ ~ x ~ ~ x ~")
  .s("sawtooth").lpf(500).lpenv(2).lpdecay(.12).decay(.2).sustain(.3)

const koto = n("0 ~ 2 ~ ~ 3 ~ 5").scale("D4:hirajoshi")
  .s("triangle").decay(.25).sustain(0).delay(.3).room(.3).gain(.5)

stack(doramu, besu, koto.mask("<0 0 0 0 1 1 1 1>"))
