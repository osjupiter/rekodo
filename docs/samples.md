# Samples

Where to find sounds for a rekodo score, how to load them, and what their licenses allow. It is written so that an AI agent can read it once, pick a sound by name and paste working code, but it works for people too.

- [sound-index.md](sound-index.md) lists every name you can use, including the drum machines and soundfonts.
- [samples.json](samples.json) is a sample map you can load with one line. It holds addresses only, no audio.

Checked on 28 December 2026. Licenses were read in the sources' own repositories, not taken from other lists. Two exceptions: WaveEdit was read in a mirror and FluidR3 in Debian's copyright file. Every score below was rendered with rekodo, except where it says otherwise.

## Start here

```js
// Lo-fi loop. Everything in it is CC0 or public domain
samples('https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/samples.json')
setcps(82/60/4)

stack(
  s("bd ~ [~ bd] ~, ~ sd ~ sd, hh*8").bank("fischer808").gain(.5).swingBy(1/6, 8),
  note("<d2 g1 c2 a1>").s("karo_uprightbass").gain(.5),
  note("<[d3,f3,a3,c4] [g3,b3,d4,f4] [c3,e3,g3,b3] [a3,c#4,e4,g4]>").s("fp_upright").gain(.18).lpf(1800).room(.3),
  note("<[~ a4 c5 ~] [b4 ~ ~ d5] [~ g4 ~ e4] ~>").s("karo_guitar").gain(.7).delay(.25).room(.4)
)
```

Three things that save time:

1. **Need nothing special?** Names like `bd`, `RolandTR909_sd`, `piano`, `kalimba` and `gm_cello` work with no `samples(...)` line at all. They come from the same places Strudel uses, with mixed licenses.
2. **Going to publish the song?** Prefer the names in `samples.json`. All of its sources state CC0 or public domain, so there is nobody to credit or ask.
3. **Pitch surprises are common.** Libraries disagree on which octave is number 4. The names in `samples.json` were measured and corrected, so `note("c4")` is C4. [Many built-in instruments](sound-index.md#vcsl-orchestra-folk-and-percussion) play an octave higher than written.

## Pick a sound

Names marked * need the `samples.json` line.

| You want | Try | License |
| --- | --- | --- |
| Clean electronic drums | `bd sd hh oh cp` (built in) | Unlicense |
| 808 | `.bank("fischer808")` * | CC0 |
| Acoustic jazz or indie drums | `.bank("virtuosity")` * | CC0 |
| 909, LinnDrum and 69 other machines | `.bank("RolandTR909")`, `.bank("LinnDrum")` | [none found](#use-with-care) |
| Punchy techno or house kick | `bd_haus` *, `bd_tek` *, `bd_klub` * | CC0 |
| Hand percussion | `conga`, `bongo`, `darbuka`, `cajon`, `framedrum`, `shaker_small` | CC0 |
| Tabla, mridangam | `tabla_tun1` *, `tabla_ghe5` *; `dhin`, `ta`, `thom` | CC0; CC BY-SA 4.0 |
| Taiko, festival bells | `bassdrum1` with `.speed(.8)`, `gm_taiko_drum:1`, `anvil`, `gong` | CC0; MIT |
| Double bass | `karo_uprightbass` * | CC0 |
| Electric bass | `karo_growlybass` *, `karo_swagbass` * | CC0 |
| Synth bass | `bass_voxy_c` *, `bass_trance_c` *, or the built-in `sawtooth` | CC0 |
| Grand piano | `akai_steinway` *, `piano` | public domain; CC BY 3.0 |
| Upright piano | `fp_upright` * | CC0 |
| Electric piano | [jRhodes](#electric-piano), `gm_epiano1:1` | CC BY 4.0; MIT |
| Nylon or jazz guitar | `fp_nylon` *, `karo_guitar` * | CC0 |
| Strings | `vsco_violins` *, `vsco_cellos` *, `vsco_violins_spic` * | CC0 |
| Brass, woodwinds | `vsco_horn` *, `vsco_trumpet` *, `vsco_flute` *, `vsco_oboe` * | CC0 |
| Koto, shakuhachi, shamisen | `dantranh` (a Vietnamese zither, close to a koto), `gm_koto`, `gm_shakuhachi:1`, `gm_shamisen:1` | CC0; see [soundfonts](#soundfonts) |
| Bells, mallets, music box | `vsco_glock` *, `vsco_marimba` *, `kalimba2`, `vibraphone`, `gm_music_box:3` | CC0; MIT |
| Choir, voices | `ambi_choir` *, `gm_choir_aahs:2` | CC0; MIT |
| Pads and drones | `swpad` ([loops and pads](#loops-and-pads)), `ambi_drone` *, `tbd_pad_1` * | Unlicense; CC0 |
| Vinyl noise, glitches | `vinyl_hiss` *, `vinyl_scratch` *, `glitch_perc1` * | CC0 |
| Moving synth tones | [wavetables](#wavetables) | CC0 |

## Load samples

```js
// 1. A sample map on GitHub. This reads strudel.json from the repository: user/repo/branch
samples('github:switchangel/pad')

// 2. Your own names for files anywhere on the web. The second argument is put in front of each one
samples({
  choir: 'ambi_choir.flac',
  snap: ['perc_snap.flac', 'perc_snap2.flac'],
}, 'github:sonic-pi-net/sonic-pi/308b0d89a9dfd7d02c2af66319b744ef3b310a7b/etc/samples')

// 3. An instrument: say which note each file is, and rekodo shifts the nearest one
samples({
  viola: {
    g3: 'Strings/Viola%20Section/susvib/ViolaEns_susvib_G2_v2_1.wav',
    d4: 'Strings/Viola%20Section/susvib/ViolaEns_susvib_D3_v2_1.wav',
  },
}, 'https://raw.githubusercontent.com/sgossner/VSCO-2-CE/52ceb82/')

// The score itself comes last
stack(s("swpad:2").slow(2), s("choir").gain(.4), s("~ snap:1").gain(.5), note("g3 [a3 d4]").s("viola").gain(.4))
```

- **The pattern goes last.** rekodo plays the last expression in the file, or everything after `$:`.
- **Double quotes make patterns.** `s("snap:1")` picks the second file. `s('snap:1')` looks for a sound with that literal name.
- **Files without a note** play unshifted at `note("c2")`. If you know the real pitch, use form 3.
- **Pin what you publish.** A commit hash in place of the branch name keeps the address working if the repository changes later. `samples.json` does this.
- **Only what is played is downloaded**, one file per note at most. Long orchestral notes are 1 to 3 MB each, which matters in the browser version.
- **Downloads are kept** in `cache/`, sample maps included. Delete the folder to pick up a map that has changed.
- **WAV, FLAC, MP3 and OGG** work. The browser version can only load from servers that allow other sites to read them (CORS). GitHub's raw addresses and Freesound previews do.
- `shabda:` addresses are not supported.

## The ready-made map

`samples.json` covers 27 instruments, 2 drum kits and 204 Sonic Pi sounds. Each file is fetched from the project that published it.

```js
samples('https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/samples.json')
setcps(100/60/4)

// Small orchestra
stack(
  note("<[d3,a3,d4] [bb2,f3,d4] [f3,a3,c4] [c3,g3,e4]>").s("vsco_cellos").attack(.15).release(.5).gain(.3),
  note("<d4 d4 c4 e4>*8").s("vsco_violins_spic").gain("[1.3 .7 .9 .7]*2"),
  note("<[a5 ~ f5 g5] [f5@3 d5] [c5 ~ a4 c5] [e5@4]>").s("vsco_flute").release(.2).gain(1.4),
  note("<d3 bb2 f3 c3>").s("vsco_horn").attack(.1).release(.4).gain(.8),
  s("timpani:3 ~ ~ ~").gain(5)
).room(.5).roomsize(6)
```

### Instruments

"Start `gain`" brings one note to a sensible level. The recordings differ a lot in volume, so set it before anything else, and go lower for chords. Notes outside the recorded range work but sound increasingly artificial.

| Name | Sound | Fits | Recorded range | Longest note | Start `gain` | Per file |
| --- | --- | --- | --- | ---: | ---: | ---: |
| `vsco_violin` | Solo violin, bowed, vibrato | slow melodies, chamber music | g3 to a6 | 17 s | 1.6 | 2.8 MB |
| `vsco_violin_pizz` | Solo violin, plucked | light ostinatos | g3 to a6 | 4 s | 2.5 | 0.7 MB |
| `vsco_violins` | Violin section, sustained | pads, high string lines | g3 to b5 | 15 s | 1.7 | 2.6 MB |
| `vsco_violins_spic` | Violin section, short bouncing bow | driving rhythms, film and game music | g3 to b5 | 2 s | 1.7 | 0.4 MB |
| `vsco_violas` | Viola section, sustained | inner voices, warm pads | c3 to b5 | 13 s | 1 | 3.3 MB |
| `vsco_cellos` | Cello section, sustained | low pads, slow bass lines | c2 to f5 | 13 s | 0.7 | 3.2 MB |
| `vsco_cellos_pizz` | Cello section, plucked | soft bass lines | c2 to f5 | 4 s | 1.4 | 1.0 MB |
| `vsco_harp` | Harp | arpeggios | d2 to d6 | 14 s | 5 | 2.3 MB |
| `vsco_flute` | Flute, vibrato | melodies, pastoral or fantasy | c4 to a6 | 11 s | 2.7 | 2.7 MB |
| `vsco_oboe` | Oboe, sustained | plaintive melodies | a#3 to d6 | 13 s | 3 | 2.3 MB |
| `vsco_clarinet` | Clarinet, sustained | soft melodies, jazz, chamber music | d3 to d6 | 12 s | 2.3 | 2.0 MB |
| `vsco_bassoon` | Bassoon, sustained | comic or dark low lines | a#1 to c5 | 10 s | 0.9 | 1.7 MB |
| `vsco_trumpet` | Trumpet, sustained, loud | fanfares, brass hits | f3 to a5 | 10 s | 0.5 | 1.6 MB |
| `vsco_horn` | French horn, sustained | heroic lines, warm chords | c2 to a3 | 10 s | 1.6 | 1.7 MB |
| `vsco_trombone` | Tenor trombone, sustained | brass chords | d#2 to f4 | 8 s | 4 | 1.3 MB |
| `vsco_tuba` | Tuba, sustained | brass bass | a#1 to a#3 | 6 s | 1.9 | 0.9 MB |
| `vsco_glock` | Glockenspiel | sparkle on top of a melody | g5 to c8 | 7 s | 9 | 1.2 MB |
| `vsco_marimba` | Marimba | minimal music, light grooves | f2 to c7 | 8 s | 4 | 2.1 MB |
| `vsco_xylo` | Xylophone | bright accents | g4 to c8 | 4 s | 0.8 | 0.9 MB |
| `karo_growlybass` | Electric jazz bass, sustained, bright strings | rock, funk | c#1 to c4 | 6 s | 0.6 | 0.8 MB |
| `karo_swagbass` | Electric bass, hardest hits | aggressive funk, rock | d#1 to a4 | 6 s | 0.8 | 0.7 MB |
| `karo_uprightbass` | Double bass, plucked | jazz, lo-fi hip hop, folk | c1 to c4 | 5 s | 0.6 | 0.6 MB |
| `karo_cello` | Solo cello, bowed | exposed low melodies | c2 to c6 | 7 s | 1.8 | 0.8 MB |
| `karo_guitar` | Hollow-body electric guitar, clean | jazz, blues, lo-fi; add `.distort()` for rock | e2 to a#5 | 6 s | 0.7 | 0.7 MB |
| `fp_nylon` | Spanish classical guitar | bossa nova, folk, ballads | g1 to a#5 | 16 s | 0.4 | 0.3 MB |
| `fp_upright` | Upright piano in a living room | lo-fi, indie, intimate pieces | b1 to a7 | 8 s | 0.3 | 0.8 MB |
| `akai_steinway` | Steinway grand piano, medium loud | anything that needs a clean piano | b0 to b6 | 14 s | 0.5 | 0.7 MB |

Sources, all CC0 unless noted: [VSCO 2 CE](https://github.com/sgossner/VSCO-2-CE) (`vsco_`), Karoryfer Samples: [Growlybass](https://github.com/sfzinstruments/karoryfer.growlybass), [Swagbass](https://github.com/sfzinstruments/karoryfer.swagbass), [Meatbass](https://github.com/sfzinstruments/karoryfer.meatbass), [Karoryfer x bigcat cello](https://github.com/sfzinstruments/karoryfer-bigcat.cello), [Black And Green Guitars](https://github.com/sfzinstruments/karoryfer.black-and-green-guitars) (`karo_`), FreePats: [classical guitar](https://github.com/freepats/spanish-classical-guitar), [upright piano](https://github.com/freepats/upright-piano-KW) (`fp_`), and [Splendid Grand Piano](https://github.com/sfzinstruments/SplendidGrandPiano) (`akai_`), which its README calls public domain samples released by Akai. That repository has no separate license file.

### Drums

```js
samples('https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/samples.json')
setcps(120/60/4)

// Acoustic kit for 2 bars, then the 808
const jazz = stack(
  s("bd ~ ~ bd ~ ~ bd ~").gain(.5),
  s("~ sd ~ sd:1").gain(.5),
  s("rd ~ rd rd:1 ~ rd:2 rd rd:1").gain(1.5)
).bank("virtuosity")

const machine = stack(
  s("bd:4 ~ ~ bd ~ bd:4 ~ ~").gain(.7),
  s("~ cp").gain(.6),
  s("hh*8").gain("[.8 .4]*4"),
  s("~ ~ ~ [~ cb]").gain(.4)
).bank("fischer808")

arrange([2, jazz], [2, machine])
```

`fischer808` is [Michael Fischer's TR-808 set](https://github.com/tidalcycles/sounds-tr808-fischer) from 1994, and `virtuosity` is [Virtuosity Drums](https://github.com/sfzinstruments/virtuosity_drums). Both are CC0. The full set of strokes is in the [index](sound-index.md#drum-kits), and the Virtuosity repository also has congas, bongos, shakers and more that this map leaves out.

### Loops and one-shots from Sonic Pi

```js
samples('https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/samples.json')
setcps(120/60/4)

stack(
  // Stretch a loop to 1 bar, cut it into 8 and play the pieces in a new order
  s("loop_breakbeat").slice(8, "0 1 <2 6> 3 4 5 [6 7] 7").loopAt(1).gain(.35),
  // A 4-bar groove, cut up and reversed
  s("loop_mika").chop(16).loopAt(4).rev().gain(.5).hpf(400),
  note("c2 ~ [~ c2] eb2").s("bass_voxy_c").clip(1).lpf(900).gain(.5),
  s("ambi_glass_hum").slow(4).gain(.3).room(.8)
)
```

`loopAt(bars)` changes speed and pitch together, like a turntable. The [index](sound-index.md#sonic-pi-sounds) lists all sounds with their lengths, and a likely tempo for each loop.

## More sources

### Electric piano

A 1977 Rhodes Mark I, recorded by Jeff Learman. The recordings are [CC BY 4.0](https://github.com/sfzinstruments/jlearman.jRhodes3d/blob/4508215a0ec6613a2af19d6f4dc7b329e0e7bba0/LICENSE) and the same file says that musicians using them to make music may treat them as CC0. Credit it if you pass the samples on, for example inside a score.

```js
samples({
  rhodes: {
    f1: 'A_029__F1_4.flac', b1: 'A_035__B1_4.flac', e2: 'A_040__E2_4.flac', a2: 'A_045__A2_4.flac',
    d3: 'A_050__D3_4.flac', g3: 'A_055__G3_4.flac', b3: 'A_059__B3_4.flac', d4: 'A_062__D4_4.flac',
    f4: 'A_065__F4_4.flac', b4: 'A_071__B4_4.flac', e5: 'A_076__E5_4.flac', a5: 'A_081__A5_4.flac',
  },
}, 'https://raw.githubusercontent.com/sfzinstruments/jlearman.jRhodes3d/4508215a0ec6613a2af19d6f4dc7b329e0e7bba0/jRhodes3d-mono/')
setcps(76/60/4)

note("<[eb3,g3,bb3,d4] [c3,eb3,g3,bb3] [f3,ab3,c4,eb4] [bb2,d3,f3,ab3]>")
  .s("rhodes").gain(.3).release(.4)
  .pan(sine.range(.3, .7).fast(4)).room(.25)
```

### Loops and pads

[switchangel/pad](https://github.com/switchangel/pad) (`swpad`, 5 long synth pads) and [switchangel/breaks](https://github.com/switchangel/breaks) (`breaks`, 5 drum loops, 2 bars each). Both carry the Unlicense. The breaks do not say what they were made from, so see [famous breaks](#famous-breaks).

```js
samples('github:switchangel/pad')
samples('github:switchangel/breaks')
setcps(165/60/4)

stack(
  s("breaks:1").loopAt(2).chop(8).gain(.7),
  s("swpad:2").slow(8).gain(.6).lpf(sine.range(500, 4000).slow(8)),
  note("<f1 f1 ab1 eb1>").s("sine").gain(.7)
)
```

### Wavetables

A wavetable is one very short wave, or a row of them, played as an oscillator. `.wt(0)` to `.wt(1)` moves along the row.

```js
const gh = 'https://raw.githubusercontent.com/'

// WaveEdit Online: 64 waves of 256 samples per file
tables(gh + 'smpldsnds/wavedit-online/1a8d80f/samples/', 256, {
  wt_braids: ['BRAIDS02.WAV', 'ORGANS01.WAV', 'SITAR.WAV'],
})
// Adventure Kid (AKWF): one wave of 600 samples per file
tables(gh + 'KristofferKarlAxelEkstrand/AKWF-FREE/8de90bf/AKWF/', 600, {
  wt_voice: ['AKWF_hvoice/AKWF_hvoice_0001.wav', 'AKWF_hvoice/AKWF_hvoice_0005.wav'],
  wt_flute: 'AKWF_flute/AKWF_flute_0001.wav',
})
setcps(110/60/4)

stack(
  note("<c2 eb2 g1 bb1>*2").s("wt_braids").wt(sine.range(0, .9).slow(2)).lpf(1200).gain(.9),
  note("[c4,eb4,g4]").s("wt_voice:1").attack(.4).release(.6).lpf(2500).gain(.4).room(.5),
  note("g5 ~ [f5 eb5] ~").s("wt_flute").decay(.3).sustain(0).delay(.4).gain(.8),
  // Built in, no tables(...) needed: wt_digital and wt_vgame
  note("c3*8").s("wt_vgame:<0 3 7>").decay(.08).sustain(0).gain(.7)
)
```

| Source | What | Files | License |
| --- | --- | ---: | --- |
| [WaveEdit Online](https://github.com/smpldsnds/wavedit-online/tree/main/samples) | Banks shared by WaveEdit users | 705 | CC0, according to the mirror's README |
| [AKWF-FREE](https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE/tree/main/AKWF) | Single waves by type: `AKWF_epiano`, `AKWF_cello`, `AKWF_eorgan`, `AKWF_vgame`, `AKWF_hvoice` and more | over 4000 | CC0 |
| [uzu-wavetables](https://github.com/tidalcycles/uzu-wavetables) | Built in as `wt_digital`, `wt_vgame` | 16 | Unlicense; CC0 (from AKWF) |

### Built-in percussion and folk instruments

```js
setcps(96/60/4)

// No samples(...) line. All of these are VCSL, CC0
stack(
  s("conga:3 ~ conga:5 conga:3 ~ conga:3 conga:5 ~").gain(1.5),
  s("cajon ~ ~ cajon ~ ~ cajon:4 ~").gain(1.2),
  s("shaker_small*8").gain("[4 2]*4"),
  // Written an octave down, because these sound an octave higher
  note("<[a2 e3 a3 c4] [f2 c3 f3 a3]>*2").s("kalimba2").gain(.35),
  note("<a3 [c4 e4]>").s("ocarina_vib").release(.2).gain(.5).room(.5)
)
```

### Soundfonts

125 General MIDI sounds, for a quick sketch or an instrument nothing else has. They come from [webaudiofontdata](https://github.com/felixroos/webaudiofontdata), which mixes several soundfonts. The number after the name picks the font, and [the index](sound-index.md#soundfonts-gm_) says which number is FluidR3 for each one.

```js
setcps(90/60/4)

stack(
  note("<[a3,c4,e4] [f3,a3,c4]>").s("gm_string_ensemble_1:2").attack(.2).release(.4).gain(.4),
  note("a4 [~ c5] e5 [d5 c5]").s("gm_shakuhachi:1").gain(.5).room(.5),
  note("a2 ~ e3 ~").s("gm_acoustic_bass:1").gain(.8),
  s("gm_taiko_drum:1 ~ ~ gm_woodblock:3").note("c3").gain(.9)
)
```

- **FluidR3**: MIT, copyright Frank Wen.
- **GeneralUser GS**: [free for any music](https://github.com/felixroos/webaudiofontdata/blob/master/sf2/GeneralUserGS_LICENSE.txt), but its author cannot vouch for the origin of every sample.
- **JCLive, Aspirin, Chaos, SBAWE32 and others**: no license found. Plain `gm_piano` with no number is one of these, and so are most names.

### Freesound

[Freesound](https://freesound.org) has the widest choice: field recordings, voices, objects, one-off effects. Filter the search by license and pick "Creative Commons 0". The other licenses there are Attribution and Attribution NonCommercial.

Downloading an original needs a free account, so rekodo cannot fetch it by itself. Download it and keep it next to the score, or load the public preview, which is a compressed MP3:

```js
// Browser version only: tested there, not from the command line
samples({ keys: 'https://cdn.freesound.org/previews/132/132051_316502-lq.mp3' })
note("<c3 eb3> g3").s("keys").room(.4)
```

This is the address Strudel's documentation uses as its example. Its license was not checked, so look it up before you publish anything with it.

### Bigger libraries

For building your own map with form 3 of [Load samples](#load-samples). Licenses were read in each repository. rekodo was only tried with the parts used above.

| Library | What | License | Octave in file names |
| --- | --- | --- | --- |
| [VCSL](https://github.com/sgossner/VCSL) | World percussion, folk instruments, organs, mallets | CC0 | mostly one too low |
| [VSCO 2 CE](https://github.com/sgossner/VSCO-2-CE) | Orchestra: also staccato, tremolo, pizzicato, mutes | CC0 | one too low, except solo violin and harp |
| [Black And Blue Basses](https://github.com/sfzinstruments/karoryfer.black-and-blue-basses), [Pastabass](https://github.com/sfzinstruments/karoryfer.pastabass), [Fashionbass](https://github.com/sfzinstruments/karoryfer.fashionbass) | Electric basses | CC0 | check |
| [Growlybass](https://github.com/sfzinstruments/karoryfer.growlybass), [Swagbass](https://github.com/sfzinstruments/karoryfer.swagbass), [Black And Green Guitars](https://github.com/sfzinstruments/karoryfer.black-and-green-guitars) | Bass and guitar: also staccato, muted notes, noises | CC0 | one too high |
| [String Cyborgs](https://github.com/sfzinstruments/karoryfer.string-cyborgs) | Distorted and looped bowed strings | CC0 | check |
| [Big Rusty Drums](https://github.com/sfzinstruments/karoryfer.big-rusty-drums), [Unruly Drums](https://github.com/sfzinstruments/karoryfer.unruly-drums) | Acoustic kits, also with brushes and mallets | CC0 | |
| [ganjo](https://github.com/sfzinstruments/ganjo) | 6-string banjo | CC0 | one too high, and 30 to 50 cents sharp |
| [Salamander Grand Piano](https://github.com/sfzinstruments/SalamanderGrandPiano) | Grand piano, 16 strengths | CC BY 3.0 | check |

To find the octave, render one note you know and compare it with `s("sine")` at the same `note`.

## Licenses

A quick reading of what each license asks. This is not legal advice.

| License | In a published song | If you pass the recording on, also inside a score |
| --- | --- | --- |
| CC0, Unlicense, public domain | Nothing to do | Nothing to do |
| MIT (FluidR3) | Nothing to do in practice | Keep the copyright and license text |
| CC BY | Credit the author | Credit the author |
| CC BY-SA | Credit the author. Whether a song must carry the same license depends on how it uses the recording, so prefer something else if unsure | Credit, and share under the same license |
| CC BY-NC | Not for commercial use | Not for commercial use |
| None found | You have no stated permission | Do not |

Pasting a sample into a score, or exporting with `--strudel`, passes the recording on. An address in `samples(...)` does not.

Credit lines you can copy:

```
Piano: Salamander Grand Piano by Alexander Holm, CC BY 3.0, https://creativecommons.org/licenses/by/3.0/
Electric piano: jRhodes3d by Jeff Learman, CC BY 4.0, https://github.com/sfzinstruments/jlearman.jRhodes3d
Mridangam: (c) Arthur Carabott 2022, performed by Harishankar V Menon, CC BY-SA 4.0
```

### Use with care

| Source | Problem |
| --- | --- |
| [tidal-drum-machines](https://github.com/ritchse/tidal-drum-machines): every built-in `.bank(...)`, such as `RolandTR909` | No license file and none in the README. Origins of the recordings are not stated. Use `fischer808` or the built-in `bd sd hh` instead |
| [Dirt-Samples](https://github.com/tidalcycles/Dirt-Samples): `casio`, `jazz`, `metal`, `east`, `space` and others | No license for the collection. A few folders have their own, and they differ |
| [clean-breaks](https://github.com/yaxu/clean-breaks), [spicule](https://github.com/yaxu/spicule), [crate](https://github.com/eddyflux/crate) | No license file |
| Dough-Fox, Dough-Amen, Dough-Amiga | No license file. The Amiga set is a conversion of old sample disks |
| [garden](https://github.com/mot4i/garden) | Free to use and adapt "as long as you credit the source", in the README only |
| [tonejs-instruments](https://github.com/nbrosowsky/tonejs-instruments) | The README says both "public domain sources" and CC BY 3.0. Treat it as CC BY |
| [smpldsnds](https://github.com/smpldsnds) mirrors | Handy and small, but copies can be out of date: its jRhodes3d still says NonCommercial. Its Mellotron set states no license, and its supersaw set is GPL |

### Famous breaks

Some files that carry a free license are named after well-known drum breaks taken from commercial records, for example `brk` in uzu-drumkit (its file name says "amen"), Sonic Pi's `loop_amen` and `AMEN_LOO.WAV` in WaveEdit. Whoever uploaded a recording of someone else's record usually cannot put it in the public domain. `samples.json` leaves these out. For a safe break, program one with `virtuosity`.

## Put a sample inside the score

A score can carry its samples as text, so it plays anywhere with nothing to download. Work with a normal file first, and let rekodo do the packing at the end.

```
# Cut a short mono piece out of a longer file. FLAC keeps the quality, MP3 or OGG are smaller
ffmpeg -ss 0 -t 1.5 -i long_recording.wav -ac 1 -ar 44100 -sample_fmt s16 hit.flac

# song.js uses it by name: samples({ hit: 'hit.flac' })
rekodo song.js song.wav

# Write song_packed.js with the audio inside. It also plays in strudel.cc
rekodo song.js --strudel song_packed.js
```

In the browser version, drop the file on the score instead.

To write the text by hand, for example from a script:

```
printf "samples({ hit: 'data:audio/flac;base64,%s' })\n" "$(base64 < hit.flac | tr -d '\n')"
```

Text is about a third bigger than the file. Only pack recordings you may pass on. [`examples/uzu.js`](../examples/uzu.js) is a full song made this way, from [CC0 recordings](../examples/uzu_samples.md).

### One recording, many sounds

Effects stretch a small recording a long way. This whole pattern is one 1.6-second choir sample:

```js
samples('https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/samples.json')
setcps(100/60/4)

stack(
  // Pad: half speed, filtered, far away
  s("ambi_choir").speed("<.5 .6>").lpf(900).attack(.2).room(.9).roomsize(8).gain(.5),
  // Stutter: the first 5% of the sample, repeated
  s("ambi_choir*8").end(.05).speed("<1 1.5 2 .75>*4").hpf(800).pan(rand).gain(.5),
  // Hat: a tiny, bright slice
  s("ambi_choir*16").begin(.3).end(.31).speed(6).hpf(6000).gain("[.9 .4]*8"),
  // Kick-like thump: very slow and very low
  s("ambi_choir ~ ambi_choir ~").begin(.1).speed(.12).clip(.35).lpf(120).gain(.9),
  // Reversed swell into the next bar
  s("~ ambi_choir").speed(-1).crush(6).delay(.4).gain(.3)
)
```

## What was not tested

- The addresses above from strudel.cc. The scores use only functions Strudel has, but they were rendered in rekodo.
- Freesound from the command line. The machine used for testing could not reach that site.
- Freesound originals, and the libraries under [Bigger libraries](#bigger-libraries) beyond the files that `samples.json` uses.
- How sounds feel by ear. Suggestions such as "fits jazz" come from what the instrument is, and levels and pitches from measurements.
