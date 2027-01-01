// A small example. It plays the same in strudel.cc and in rekodo
setcps(112 / 60 / 4)
const bars = 8

const drums = stack(
  s("bd ~ ~ bd ~ ~ bd ~").gain(.9),
  s("~ cp").gain(.38).room(.15),
  s("hh*8").gain("<.4 .24>*8").pan("<.3 .7>*8")
).bank("RolandTR808")

const bass = note("<d1 d1 f1 c1>").struct("x ~ ~ x ~ ~ x ~")
  .s("sawtooth").lpf(500).lpenv(2).lpdecay(.12).decay(.2).sustain(.3)

const melody = n("0 ~ 2 ~ ~ 3 ~ 5").scale("D4:hirajoshi")
  .s("triangle").decay(.25).sustain(0).delay(.3).room(.3).gain(.8).pan("<.4 .6>*8").orbit(2)

stack(drums, bass, melody.mask("<0 0 0 0 1 1 1 1>")).postgain(1.2)
