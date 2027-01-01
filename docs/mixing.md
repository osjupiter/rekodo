# Mixing

How to balance a rekodo score when you cannot hear it. Written for AI agents, but it works for people too. `analyze` gives the numbers, and this says what to make of them.

## Before anything else

1. **The person's ears win.** If they say the lead is buried, it is, whatever the numbers say. The numbers tell you how far to move something and whether it worked.
2. **Compare sounds over the same bars.** `analyze 33 48` gives every sound in those bars. The lead of the chorus against the pad of the verse says nothing.
3. **Turn things down before you turn things up.** If the lead is buried, lower what covers it first.
4. **Change one thing, measure, then `loop` those bars** so that the person can judge.

With Connect AI, `analyze` is a command of the script and a tool of the MCP server. With the program it is `rekodo song.js --analyze all`, or `--analyze 33-48`. Both give the same. The program is faster for a long song that you measure often.

## What the numbers mean

| Number | Meaning | Look out for |
| --- | --- | --- |
| `lufs` | How loud it sounds. Bass counts for less, as it does for ears. 1 is barely noticeable, 3 is clear, 10 is about twice as loud | A song for streaming ends up around -14. Dance and hip-hop are often louder, acoustic music quieter |
| `peak` | The highest point in dB. Above 0 it is distorted in the WAV | Keep the song at or below -1, because MP3 and streaming add a little |
| `low`, `mid`, `high` | Percent of the loudness below 250 Hz, between, and above 4 kHz | Compare a sound or a part with others, not with a fixed goal |
| `width` | 0 is the same on both sides, 0.5 is two unrelated sides | Above 0.5, parts of it cancel out on a phone speaker. Bass and kick belong near 0 |

A sound alone is measured without the others, so ducking by a kick does not show in its number.

## Where to start

How far below `total` each sound sits over the same busy bars. These are starting points from mixing practice, not rules.

| Sound | Below `total` |
| --- | --- |
| Lead: melody, voice, hook | 2 to 5 |
| Chords, pads, rhythm guitar | 5 to 9, and below the lead |
| Kick and snare, each | 5 to 9 |
| Bass | 7 to 11 |
| Hi-hats, shakers, small percussion | 15 to 25 |

To move a sound by some dB, multiply its `gain` by:

| dB | -12 | -9 | -6 | -3 | +3 | +6 |
| --- | --- | --- | --- | --- | --- | --- |
| times | 0.25 | 0.35 | 0.5 | 0.71 | 1.41 | 2 |

The last `.gain()` replaces the ones before it, and so does the last `.postgain()`. So use `.velocity(0.5)` to scale one sound: it multiplies the gain that is there. Keep `.postgain()` for the whole song, at the very end. It would replace any inside.

## What people say, and what to do

**"I can't hear the melody."** Look at the bars with the melody. If a pad or the brass is within 3 of it, lower that by 3 to 6 dB. If their `mid` is the same, take the pad out of the way with a filter, or put it an octave lower.

```js
stack(
  note("<c5 e5 g5 e5>*2").s("gm_flute").gain(.6),
  // out of the way of the melody: quieter, darker, and to the sides
  note("<[c4,e4,g4] [a3,c4,e4]>").s("supersaw").gain(.12).lpf(1400).hpf(200).spread(.9)
)
```

**"It sounds muddy."** Too many sounds have something to say below 500 Hz. Cut the bottom of everything that is not kick or bass.

| Sound | `hpf` |
| --- | --- |
| Hi-hats, shakers | 400 |
| Snare, clap | 120 |
| Pads, chords, guitars, keys | 100 to 200 |
| Lead | 100 to 200 |
| Bass | 35 |

Reverb on low notes is mud as well. Keep `room` off the bass and the kick.

**"The kick has no punch."** The bass covers it. Let the kick push the bass away for a moment. Put the bass on an orbit of its own.

```js
stack(
  s("bd*4").bank("RolandTR909").gain(.9).duckorbit(3).duckattack(.12).duckdepth(.6),
  note("c2*8").s("sawtooth").lpf(500).hpf(35).gain(.5).orbit(3)
)
```

**"The chorus doesn't lift."** Compare the `parts`. If the chorus is less than 2 louder than what comes before it, it will feel flat. Making everything louder is the last thing to try. Take something out of the bars before it, so that there is somewhere to go: no bass for a bar, fewer drums, a lower register, a darker filter.

```js
const before = stack(s("~ sd").gain(.5), note("c4 e4 g4 e4").s("gm_epiano1").lpf(900).gain(.4))
const chorus = stack(s("bd*4, ~ sd, hh*8").gain(.5), note("c5 e5 g5 e5").s("gm_epiano1").gain(.5), note("c2*4").s("sawtooth").lpf(600).gain(.3))
arrange([4, before], [4, chorus])
```

**"It's harsh" or "it hurts."** Ears are most sensitive between 2 and 5 kHz. Find the sound with the most `high` among the loud ones and close its filter a little (`lpf(6000)`), or lower it. Distortion and `crush` are the usual causes.

**"It sounds thin" or "cheap."** Often it is the sound and not the mix. Plain waveforms are thin: [samples.md](samples.md) has real instruments. Otherwise double the part an octave lower, quietly.

**"It sounds flat, like mono."** `width` is near 0 everywhere. Leave kick, bass and lead in the middle and move the rest: `pan` for single sounds, `jux(rev)` for patterns, `spread` for a supersaw with `unison`, `room` for depth. Put each sound in one place. If everything is wide, nothing is.

```js
stack(
  s("bd*2").gain(.8),
  s("hh*8").gain(.25).pan(.3),
  n("0 2 4 7").scale("C4:major").s("gm_marimba").gain(.4).jux(rev),
  note("[c4,e4,g4]").s("supersaw").unison(5).spread(.9).lpf(1500).gain(.1)
)
```

**"It distorts."** `peak` is above 0. Lower the whole song at the end with `.postgain(.7)`, which is 3 dB. One sound far above the others is the cause more often than the sum of them.

## At the end

1. `analyze` the whole song.
2. Is `peak` at -1 or below? If not, lower the `postgain` of the whole song.
3. Is `lufs` where the style wants it? Move the same `postgain`. If `peak` stops you before the loudness is right, a few hits stick out: lower the kick or the snare by 2 or 3 dB and raise the whole song.
4. Do the `parts` tell the story of the song, quiet where it should be and loud where it should be?

rekodo has no limiter for the whole song yet, so the balance has to do that work.

## Sources

The starting points and the idea to judge by perceived loudness come from the mixing references of [reaper-mcp](https://github.com/mthines/reaper-mcp) (MIT, © 2026 Mads Thines Coello), rewritten and changed for rekodo. Loudness is measured as in ITU-R BS.1770. The goals for streaming are the ones that [iZotope](https://www.izotope.com/en/learn/mastering-for-streaming-platforms) and others give.
