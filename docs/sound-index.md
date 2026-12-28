# Sound index

Every sound name that is ready to use in a rekodo score, grouped by where it comes from. [samples.md](samples.md) explains how to load them, which licenses apply and which to pick.

Lengths, levels and pitches were measured from the files on 28 December 2026. Every name was rendered once with rekodo and made a sound, except `tom_mallet`, which does not load, and the drum machines, where the addresses were checked and a few were rendered. Nobody listened to every file: descriptions come from file names, the sources' own documentation and those measurements.

`name:3` or `.n(3)` picks the fourth file of a sound. Numbers in brackets say how many files a name has.

- [In `docs/samples.json`](#in-docssamplesjson): needs one `samples(...)` line. CC0 or public domain
- [Built in](#built-in): works with no `samples(...)` line. Mixed licenses
- [Soundfonts](#soundfonts-gm_): `gm_*`, also built in

## In `docs/samples.json`

```js
samples('https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/samples.json')
s("bd*4").bank("fischer808")
```

### Instruments

These follow `note(...)` and are in tune with it. The table with ranges and levels is in [samples.md](samples.md#instruments).

`vsco_violin`, `vsco_violin_pizz`, `vsco_violins`, `vsco_violins_spic`, `vsco_violas`, `vsco_cellos`, `vsco_cellos_pizz`, `vsco_harp`, `vsco_flute`, `vsco_oboe`, `vsco_clarinet`, `vsco_bassoon`, `vsco_trumpet`, `vsco_horn`, `vsco_trombone`, `vsco_tuba`, `vsco_glock`, `vsco_marimba`, `vsco_xylo`, `karo_growlybass`, `karo_swagbass`, `karo_uprightbass`, `karo_cello`, `karo_guitar`, `fp_nylon`, `fp_upright`, `akai_steinway`

### Drum kits

Use `s("bd sd").bank("fischer808")`, or the full name `s("fischer808_bd")`.

**`fischer808`**: Roland TR-808, recorded by Michael Fischer in 1994. CC0

- `bd` bass drum (8), `sd` snare (6), `rim` rimshot or cross-stick, `cp` clap, `hh` closed hi-hat, `oh` open hi-hat (4), `cr` crash cymbal (4), `cb` cowbell, `sh` maracas, `clave` claves, `ht` high tom (3), `mt` mid tom (3), `lt` low tom (3), `hc` high conga, `mc` mid conga, `lc` low conga

**`virtuosity`**: Acoustic jazz kit played with sticks, Virtuosity Drums. CC0

- `bd` bass drum (4), `sd` snare (6), `rim` rimshot or cross-stick (3), `hh` closed hi-hat (6), `hp` hi-hat pedal (2), `oh` open hi-hat (4), `rd` ride (5), `cr` crash cymbal (3), `ht` high tom (3), `lt` low tom (3)

The `fischer808` variations are knob settings. For `bd`, 0 is the middle setting, 1 to 4 go from the shortest to the longest decay, 5 is brighter, 6 and 7 are darker. `virtuosity` hits come from different distances to the microphone, so the hi-hat, ride and toms need a `gain` of about 2 to 4 against the bass drum and snare.

### Sonic Pi sounds

The names are the ones Sonic Pi uses. All CC0 according to [Sonic Pi's own list](https://github.com/sonic-pi-net/sonic-pi/blob/308b0d89a9dfd7d02c2af66319b744ef3b310a7b/etc/samples/README.md), which links every original. Left out: `loop_amen` and `loop_amen_full` ([why](samples.md#famous-breaks)). Seconds in brackets.

- Bass drums: `bd_808` (0.6), `bd_ada` (0.1), `bd_boom` (1.7), `bd_chip` (0.1), `bd_fat` (0.2), `bd_gas` (0.5), `bd_haus` (0.2), `bd_jazz` (0.7), `bd_klub` (0.4), `bd_mehackit` (0.8), `bd_pure` (0.4), `bd_sone` (0.4), `bd_tek` (0.2), `bd_zome` (0.5), `bd_zum` (0.1)
- Snares: `sn_dolf` (0.4), `sn_dub` (0.3), `sn_generic` (0.6), `sn_zome` (0.5)
- Hi-hats and rides: `hat_bdu` (0.1), `hat_cab` (0.2), `hat_cats` (0.4), `hat_gem` (0.1), `hat_gnu` (0.2), `hat_gump` (0.5), `hat_hier` (0.1), `hat_len` (0.9), `hat_mess` (0.3), `hat_metal` (0.9), `hat_noiz` (0.4), `hat_psych` (0.2), `hat_raw` (0.2), `hat_sci` (0.1), `hat_snap` (0.2), `hat_star` (0.1), `hat_tap` (0.2), `hat_yosh` (0.1), `hat_zan` (0.2), `hat_zap` (0.1), `hat_zild` (0.2), `ride_tri` (4.7), `ride_via` (5.1)
- Acoustic drum kit: `drum_bass_hard` (0.7), `drum_bass_soft` (0.6), `drum_cowbell` (0.3), `drum_cymbal_closed` (0.2), `drum_cymbal_hard` (1.6), `drum_cymbal_open` (1.8), `drum_cymbal_pedal` (0.3), `drum_cymbal_soft` (0.9), `drum_heavy_kick` (0.3), `drum_roll` (6.2), `drum_snare_hard` (0.4), `drum_snare_soft` (0.3), `drum_splash_hard` (2.6), `drum_splash_soft` (1.9), `drum_tom_hi_hard` (0.7), `drum_tom_hi_soft` (0.6), `drum_tom_lo_hard` (1.0), `drum_tom_lo_soft` (0.9), `drum_tom_mid_hard` (0.7), `drum_tom_mid_soft` (0.7)
- Electronic percussion and blips: `elec_beep` (0.1), `elec_bell` (0.3), `elec_blip` (0.2), `elec_blip2` (0.2), `elec_blup` (0.7), `elec_bong` (0.3), `elec_chime` (2.3), `elec_cymbal` (0.6), `elec_filt_snare` (1.5), `elec_flip` (0.07), `elec_fuzz_tom` (0.4), `elec_hi_snare` (0.2), `elec_hollow_kick` (0.2), `elec_lo_snare` (0.7), `elec_mid_snare` (0.7), `elec_ping` (0.2), `elec_plip` (0.2), `elec_pop` (0.09), `elec_snare` (0.4), `elec_soft_kick` (0.1), `elec_tick` (0.02), `elec_triangle` (0.2), `elec_twang` (0.6), `elec_twip` (0.1), `elec_wood` (0.5)
- Bass notes. All are the note C and play unshifted at `note("c2")`, except `bass_dnb_f`, which is an F. `bass_hit_c` is more of a kick: `bass_dnb_f` (0.9), `bass_drop_c` (2.4), `bass_hard_c` (1.5), `bass_hit_c` (0.6), `bass_thick_c` (4.0), `bass_trance_c` (3.6), `bass_voxy_c` (6.2), `bass_voxy_hit_c` (0.5), `bass_woodsy_c` (3.2)
- Ambient textures: `ambi_choir` (1.6), `ambi_dark_woosh` (3.7), `ambi_drone` (4.4), `ambi_glass_hum` (10.0), `ambi_glass_rub` (3.1), `ambi_haunted_hum` (9.8), `ambi_lunar_land` (7.4), `ambi_piano` (2.8), `ambi_sauna` (9.0), `ambi_soft_buzz` (0.8), `ambi_swoosh` (1.9)
- Guitar phrases, in E: `guit_e_fifths` (6.0), `guit_e_slide` (4.3), `guit_em9` (10.0), `guit_harmonics` (3.5)
- Tabla: `tabla_dhec` (0.3), `tabla_ghe1` (0.6), `tabla_ghe2` (2.7), `tabla_ghe3` (2.4), `tabla_ghe4` (0.8), `tabla_ghe5` (3.6), `tabla_ghe6` (3.6), `tabla_ghe7` (2.1), `tabla_ghe8` (0.6), `tabla_ke1` (0.04), `tabla_ke2` (0.04), `tabla_ke3` (0.08), `tabla_na` (0.7), `tabla_na_o` (1.5), `tabla_na_s` (0.2), `tabla_re` (0.3), `tabla_tas1` (1.1), `tabla_tas2` (1.4), `tabla_tas3` (1.2), `tabla_te1` (0.2), `tabla_te2` (0.3), `tabla_te_m` (0.3), `tabla_te_ne` (0.1), `tabla_tun1` (2.3), `tabla_tun2` (2.7), `tabla_tun3` (2.1)
- Percussion and effects: `misc_burp` (0.8), `misc_cineboom` (7.9), `misc_crow` (0.5), `perc_bell` (6.7), `perc_bell2` (5.5), `perc_door` (2.5), `perc_impact1` (1.1), `perc_impact2` (0.9), `perc_snap` (0.3), `perc_snap2` (0.2), `perc_swash` (0.3), `perc_swoosh` (0.6), `perc_till` (2.7), `vinyl_backspin` (1.1), `vinyl_hiss` (8.0), `vinyl_rewind` (2.7), `vinyl_scratch` (0.3)
- Glitches, phones and robots: `glitch_bass_g` (1.9), `glitch_perc1` (1.8), `glitch_perc2` (0.9), `glitch_perc3` (1.1), `glitch_perc4` (0.9), `glitch_perc5` (0.9), `glitch_robot1` (1.0), `glitch_robot2` (0.9), `mehackit_phone1` (1.2), `mehackit_phone2` (1.3), `mehackit_phone3` (1.8), `mehackit_phone4` (1.5), `mehackit_robot1` (0.9), `mehackit_robot2` (1.0), `mehackit_robot3` (1.2), `mehackit_robot4` (2.0), `mehackit_robot5` (1.5), `mehackit_robot6` (2.5), `mehackit_robot7` (0.5)
- The Black Dog: pads and small percussion: `tbd_fxbed_loop` (7.4), `tbd_highkey_c4` (1.1), `tbd_pad_1` (2.0), `tbd_pad_2` (3.2), `tbd_pad_3` (3.0), `tbd_pad_4` (2.5), `tbd_perc_blip` (0.1), `tbd_perc_hat` (0.1), `tbd_perc_tap_1` (0.1), `tbd_perc_tap_2` (0.1), `tbd_voctone` (3.7)

Loops. The tempo is worked out from the length, assuming 4 beats to a bar, so it is a guess that fits the arithmetic. `.loopAt(bars)` makes any of them follow your tempo.

| Name | Length | Fits |
| --- | ---: | --- |
| `arovane_beat_a` | 14.77 s | 8 bars at 130 BPM |
| `arovane_beat_b` | 14.77 s | 8 bars at 130 BPM |
| `arovane_beat_c` | 7.39 s | 4 bars at 130 BPM |
| `arovane_beat_d` | 11.08 s | 6 bars at 130 BPM |
| `arovane_beat_e` | 11.07 s | 6 bars at 130 BPM |
| `loop_3d_printer` | 7.96 s | no clear tempo |
| `loop_breakbeat` | 1.90 s | 1 bar at 126 BPM |
| `loop_compus` | 6.49 s | 4 bars at 148 BPM |
| `loop_drone_g_97` | 4.95 s | 2 bars at 97 BPM |
| `loop_electric` | 2.47 s | 1 bar at 97 BPM |
| `loop_garzul` | 8.00 s | 4 bars at 120 BPM |
| `loop_industrial` | 0.88 s | half a bar at 136 BPM |
| `loop_mehackit1` | 2.47 s | 1 bar at 97 BPM |
| `loop_mehackit2` | 2.47 s | 1 bar at 97 BPM |
| `loop_mika` | 8.00 s | 4 bars at 120 BPM |
| `loop_perc1` | 2.47 s | 1 bar at 97 BPM |
| `loop_perc2` | 2.47 s | 1 bar at 97 BPM |
| `loop_safari` | 8.01 s | 4 bars at 120 BPM |
| `loop_tabla` | 10.67 s | 4 bars at 90 BPM |
| `loop_weirdo` | 4.95 s | 2 bars at 97 BPM |

## Built in

rekodo looks a name up here when the score has no `samples(...)` entry for it, in this order. The first list wins.

### Drums: uzu-drumkit

Electronic kit. Unlicense (public domain), but see [famous breaks](samples.md#famous-breaks) for `brk`.

- `bd` (8), `brk`, `cb`, `cp` (2), `cr` (2), `hh` (5), `ht`, `lt`, `misc` (5), `mt`, `oh` (4), `rd`, `rim` (2), `sd` (5), `sh`, `tb`

### Drum machines

Use `.bank("RolandTR909")`. Upper and lower case do not matter, and short names such as `tr909` work. **No license was found for these recordings** ([details](samples.md#use-with-care)).

| Bank | Sounds |
| --- | --- |
| `AJKPercusyn` | bd cb(2) ht sd |
| `AkaiLinn` | bd cb cp cr hh ht lt mt oh rd sd sh tb |
| `AkaiMPC60` | bd(2) cp cr hh ht lt misc(2) mt oh perc(5) rd rim sd(3) |
| `AkaiXR10` | bd(10) cb cp cr(3) hh(2) ht lt(2) misc(4) mt(2) oh perc(15) rd rim(2) sd(10) sh tb |
| `AlesisHR16` | bd cp hh ht lt oh perc(8) rim sd sh(3) |
| `AlesisSR16` | bd(13) cb cp cr(2) hh(3) misc(3) oh(4) perc(7) rd(3) rim sd(12) sh tb |
| `BossDR110` | bd cp cr hh oh rd sd |
| `BossDR220` | bd cp cr hh ht lt mt oh perc rd sd |
| `BossDR55` | bd(2) hh(2) rim sd(8) |
| `BossDR550` | bd(5) cb(2) cp cr hh(2) ht(3) lt(3) misc(3) mt(2) oh(2) perc(11) rd(2) rim sd(6) sh(2) tb |
| `CasioRZ1` | bd cb cp cr hh ht lt mt rd(2) rim sd |
| `CasioSK1` | bd hh ht mt oh sd |
| `CasioVL1` | bd hh sd |
| `DoepferMS404` | bd(2) hh lt oh sd |
| `EmuDrumulator` | bd cb cp cr hh ht lt mt oh perc rim sd |
| `EmuModular` | bd(2) misc perc(2) |
| `EmuSP12` | bd(14) cb cp cr hh(2) ht(6) lt(6) misc(7) mt(4) oh perc rd rim(2) sd(21) |
| `KorgDDM110` | bd cp cr hh ht(2) lt(2) oh rim sd |
| `KorgKPR77` | bd cp hh oh sd |
| `KorgKR55` | bd cb cr hh ht oh perc(2) rim sd |
| `KorgKRZ` | bd cr fx(2) hh ht lt misc oh rd sd(2) |
| `KorgM1` | bd(3) cb cp cr hh(2) ht(2) misc(16) mt oh(2) perc(7) rd rim sd(4) sh tb |
| `KorgMinipops` | bd(7) hh(4) misc(4) oh(4) sd(13) |
| `KorgPoly800` | bd(4) |
| `KorgT3` | bd(5) cp hh(2) misc(4) oh(2) perc(4) rim sd(5) sh(3) |
| `Linn9000` | bd cb(2) cr(2) hh ht(2) lt(2) mt oh perc(3) rd(2) rim sd tb |
| `LinnDrum` | bd cb cp cr hh(3) ht(2) lt(2) mt oh perc(6) rd rim(3) sd(3) sh tb |
| `LinnLM1` | bd(4) cb cp hh ht lt oh perc(3) rim sd sh tb |
| `LinnLM2` | bd(4) cb cp cr hh(2) ht lt mt oh(2) rd rim(2) sd(4) sh tb |
| `MFB512` | bd cp cr hh ht lt mt oh sd |
| `MPC1000` | bd(5) cp hh(4) oh perc sd(4) sh |
| `MoogConcertMateMG1` | bd(3) sd(2) |
| `OberheimDMX` | bd(3) cp cr hh ht lt mt oh rd rim sd(3) sh tb |
| `RhodesPolaris` | bd(4) misc(4) sd(4) |
| `RhythmAce` | bd(3) hh ht lt oh perc(6) sd(3) |
| `RolandCompurhythm1000` | bd cb cp cr hh ht lt mt oh perc(3) rd rim sd |
| `RolandCompurhythm78` | bd cb hh(2) misc(4) oh(2) perc(8) sd tb |
| `RolandCompurhythm8000` | bd cb cp cr hh ht lt mt oh perc(2) rim sd |
| `RolandD110` | bd cb(2) cr hh lt oh(2) perc(3) rd rim sd(3) sh tb |
| `RolandD70` | bd(4) cb cp cr hh lt mt oh perc rd rim sd(5) sh |
| `RolandDDR30` | bd(8) ht(4) lt(4) sd(8) |
| `RolandJD990` | bd(10) cb cp cr hh(4) ht lt(5) misc(12) mt(2) oh(2) perc(6) rd sd(15) tb |
| `RolandMC202` | bd(5) ht(3) perc |
| `RolandMC303` | bd(16) cb(2) cp(8) fx(2) hh(6) ht(5) lt(5) misc(8) mt(6) oh(5) perc(39) rd(2) rim(6) sd(26) sh(7) tb(5) |
| `RolandMT32` | bd cb cp cr hh ht lt mt oh(2) perc(13) rd rim sd(2) sh(2) tb |
| `RolandR8` | bd(7) cb cp cr hh(2) ht(4) lt(4) mt(4) oh perc(8) rd(2) rim(2) sd(12) sh(2) tb |
| `RolandS50` | bd(4) cb cp cr(2) ht lt(2) misc(6) mt oh perc(14) rd sd(3) sh(4) tb(2) |
| `RolandSH09` | bd(43) |
| `RolandSystem100` | bd(15) hh(2) misc(2) oh(3) perc(19) sd(21) |
| `RolandTR505` | bd cb(2) cp cr hh ht lt mt oh perc(3) rd rim sd |
| `RolandTR606` | bd cr hh ht lt oh sd |
| `RolandTR626` | bd(2) cb cp cr(2) hh ht(2) lt(2) mt(2) oh perc(8) rd(2) rim sd(3) sh tb |
| `RolandTR707` | bd(2) cb cp cr hh ht lt mt oh rim sd(2) tb |
| `RolandTR727` | perc(10) sh(2) |
| `RolandTR808` | bd(25) cb(2) cp(5) cr(25) hh ht(5) lt(5) mt(5) oh(5) perc(16) rim sd(25) sh(2) |
| `RolandTR909` | bd(4) cp(5) cr(5) hh(4) ht(9) lt(9) mt(9) oh(5) rd(5) rim(3) sd(16) |
| `SakataDPM48` | bd(3) cp cr hh(2) ht lt(2) mt oh perc(2) rd rim sd(2) sh(2) |
| `SequentialCircuitsDrumtracks` | bd cb cp cr hh ht oh rd rim sd sh tb |
| `SequentialCircuitsTom` | bd cp cr hh ht(2) oh sd |
| `SergeModular` | bd misc perc(5) |
| `SimmonsSDS400` | ht(3) lt(6) mt(8) sd(3) |
| `SimmonsSDS5` | bd(12) hh(5) ht(3) lt(8) mt(6) oh(2) rim(7) sd(21) |
| `SoundmastersR88` | bd cr hh oh sd(2) |
| `UnivoxMicroRhythmer12` | bd hh oh sd |
| `ViscoSpaceDrum` | bd(11) cb hh(6) ht(7) lt(2) misc(2) mt(2) oh(3) perc(2) rim sd(3) |
| `XdrumLM8953` | bd(3) cr hh(2) ht(2) lt(2) mt(2) oh rd rim(2) sd(5) tb |
| `YamahaRM50` | bd(103) cb(6) cp(2) cr(22) hh(18) ht(25) lt(49) misc(28) mt(34) oh(12) perc(56) rd(13) sd(108) sh(6) tb(3) |
| `YamahaRX21` | bd cp cr hh ht lt mt oh sd |
| `YamahaRX5` | bd(2) cb fx hh lt oh rim sd(3) sh tb |
| `YamahaRY30` | bd(13) cb(2) cp cr(2) hh(4) ht(3) lt(3) misc(8) mt(2) oh(4) perc(13) rd(3) rim(2) sd(21) sh(2) tb |
| `YamahaTG33` | bd(4) cb(3) cp cr(3) fx ht(2) lt(2) misc(10) mt(2) oh perc(12) rd(2) rim sd(5) sh tb |

### Piano

- `piano`: Salamander Grand Piano, a0 to c8. CC BY 3.0, credit Alexander Holm. Sounds at the written pitch

### VCSL: orchestra, folk and percussion

All CC0, from the [Versilian Community Sample Library](https://github.com/sgossner/VCSL).

Percussion. Files with different numbers are different strokes, strengths or microphones. `tom_mallet` is on the list but does not load, because its addresses in the map Strudel publishes are wrong:

- `ballwhistle` (2), `bassdrum1` (8), `bassdrum2` (30), `bongo` (28), `conga` (34), `darbuka` (20), `framedrum` (18), `snare_modern` (72), `snare_hi` (8), `snare_low` (20), `snare_rim` (4), `timpani` (30), `timpani_roll` (10), `timpani2` (204), `tom_mallet` (8), `tom_stick` (8), `tom_rim` (6), `tom2_mallet` (8), `tom2_stick` (8), `tom2_rim` (6), `trainwhistle` (6), `siren` (5), `didgeridoo` (12), `agogo` (5), `anvil` (9), `brakedrum` (17), `cabasa` (6), `cajon` (18), `clap` (10), `clash` (10), `clash2` (5), `clave` (6), `cowbell` (13), `fingercymbal`, `flexatone` (8), `gong` (7), `gong2` (6), `guiro` (5), `handbells` (3), `hihat` (15), `marktrees` (6), `oceandrum` (3), `ratchet` (8), `shaker_large` (6), `shaker_small` (16), `slapstick` (5), `sleighbells` (6), `slitdrum` (6), `sus_cymbal` (25), `sus_cymbal2` (23), `tambourine` (7), `tambourine2` (7), `triangles` (37), `vibraslap` (4), `woodblock` (10)

**Pitched sounds. Most of them sound an octave higher than you write**, because the library numbers its octaves differently. Strudel loads the same map, so expect the same there. "Plays" is what `note("c4")` gives. Two notes of each were measured.

| Name | Plays | Start `gain` | Name | Plays | Start `gain` |
| --- | --- | ---: | --- | --- | ---: |
| `recorder_alto_stacc` | c5 | 2.4 | `dantranh` | c5 | 1.3 |
| `recorder_alto_vib` | c5 | 3 | `dantranh_tremolo` | c5 | 1.1 |
| `recorder_alto_sus` | c5 | 6 | `dantranh_vibrato` | c5 | 2.8 |
| `recorder_bass_stacc` | c5 | 6 | `kawai` | c5 | 1.3 |
| `recorder_bass_vib` | c5 | 3 | `steinway` | c4 | 0.6 |
| `recorder_bass_sus` | c5 | 4 | `psaltery_pluck` | c5 | 2.1 |
| `recorder_soprano_stacc` | c5 | 3 | `psaltery_spiccato` | c5 | 4 |
| `recorder_soprano_sus` | c5 | 3 | `psaltery_bow` | c5 | 6 |
| `recorder_tenor_stacc` | c5 | 6 | `clavisynth` | c6 | 2.1 |
| `recorder_tenor_vib` | c5 | 5 | `fmpiano` | c4 | 2.1 |
| `recorder_tenor_sus` | c5 | 6 | `piano1` | c5 | 2 |
| `ocarina_small_stacc` | c5 | 1.4 | `wineglass` | c5 | 11 |
| `ocarina_small` | c5 | 1.5 | `wineglass_slow` | c5 | 20 |
| `ocarina` | c5 | 1 | `balafon_hard` | c5 | 1.3 |
| `ocarina_vib` | c5 | 0.5 | `balafon_soft` | c5 | 2.6 |
| `pipeorgan_loud_pedal` | unclear | 1 | `balafon` | c5 | 2 |
| `pipeorgan_loud` | c4 | 4 | `belltree` | unclear | 74 |
| `pipeorgan_quiet_pedal` | c5 | 2.4 | `glockenspiel` | c5 | 25 |
| `pipeorgan_quiet` | c5 | 7 | `handchimes` | c5 | 1.7 |
| `organ_4inch` | c6 | 7 | `kalimba` | c5 | 1.4 |
| `organ_8inch` | c5 | 4 | `kalimba2` | c5 | 0.4 |
| `organ_full` | c5 | 1.9 | `kalimba3` | c5 | 0.8 |
| `harmonica` | c5 | 1.8 | `kalimba4` | c5 | 4 |
| `harmonica_soft` | c5 | 4 | `kalimba5` | c5 | 0.5 |
| `harmonica_vib` | c5 | 0.7 | `marimba` | c5 | 47 |
| `super64` | c5 | 0.8 | `tubularbells` | unclear | 5 |
| `super64_acc` | c5 | 1.7 | `tubularbells2` | c4 | 0.5 |
| `super64_vib` | c5 | 0.9 | `vibraphone` | c5 | 0.8 |
| `saxello` | c5 | 1 | `vibraphone_soft` | c5 | 2 |
| `saxello_stacc` | c5 | 0.8 | `vibraphone_bowed` | c5 | 14 |
| `saxello_vib` | c5 | 1 | `xylophone_hard_pp` | c5 | 1.3 |
| `sax` | c5 | 1.9 | `xylophone_hard_ff` | c5 | 0.7 |
| `sax_stacc` | c5 | 2 | `xylophone_medium_ff` | c5 | 0.8 |
| `sax_vib` | c5 | 6 | `xylophone_medium_pp` | c5 | 4 |
| `harp` | c4 | 6 | `xylophone_soft_pp` | c5 | 5 |
| `folkharp` | c5 | 1.8 | `xylophone_soft_ff` | c5 | 1.3 |
| `strumstick` | c5 | 0.7 | | | |

`dantranh` is up to 50 cents sharp on low notes, and `wineglass` up to 60 cents.

### Mridangam

South Indian drum. CC BY-SA 4.0, (c) Arthur Carabott 2022, performed by Harishankar V Menon.

- `gumki` (14), `ka` (12), `nam` (8), `ta` (9), `ki` (7), `dhin` (8), `na` (12), `chaapu` (13), `dhum` (7), `ardha` (20), `thom` (7), `dhi` (7), `tha` (7)

### Dirt-Samples, a small part

No license for the collection as a whole.

- `casio` (3), `crow` (4), `insect` (3), `wind` (10), `jazz` (8), `metal` (10), `east` (9), `space` (18), `numbers` (9)

### Wavetables: uzu-wavetables

Public domain or CC0. Play them with `note(...)` and move through the table with `.wt(0..1)`.

- `wt_digital` (5), `wt_vgame` (11)

## Soundfonts (`gm_`)

The 125 General MIDI style sounds Strudel offers. Each name has several versions taken from different soundfonts, and `gm_piano:1` picks the second. The number in brackets is the version from FluidR3, whose MIT license is clear. "no FluidR3" means there is none, so check the license before publishing. All follow `note(...)`.

- Keys: `gm_piano` (1), `gm_epiano1` (1), `gm_epiano2` (1), `gm_harpsichord` (1), `gm_clavinet` (1), `gm_drawbar_organ` (3), `gm_percussive_organ` (3), `gm_rock_organ` (3), `gm_church_organ` (3), `gm_reed_organ` (3), `gm_accordion` (1), `gm_harmonica` (0), `gm_bandoneon` (3)
- Bells and mallets: `gm_celesta` (3), `gm_glockenspiel` (3), `gm_music_box` (3), `gm_vibraphone` (3), `gm_marimba` (3), `gm_xylophone` (3), `gm_tubular_bells` (2), `gm_dulcimer` (2), `gm_tinkle_bell` (no FluidR3), `gm_steel_drums` (0)
- Guitars: `gm_acoustic_guitar_nylon` (3), `gm_acoustic_guitar_steel` (3), `gm_electric_guitar_jazz` (3), `gm_electric_guitar_clean` (2), `gm_electric_guitar_muted` (7), `gm_overdriven_guitar` (0), `gm_distortion_guitar` (0), `gm_guitar_harmonics` (1)
- Basses: `gm_acoustic_bass` (1), `gm_electric_bass_finger` (1), `gm_electric_bass_pick` (1), `gm_fretless_bass` (no FluidR3), `gm_slap_bass_1` (2), `gm_slap_bass_2` (1), `gm_synth_bass_1` (1), `gm_synth_bass_2` (1)
- Strings and voices: `gm_violin` (3), `gm_viola` (1), `gm_cello` (1), `gm_contrabass` (no FluidR3), `gm_tremolo_strings` (no FluidR3), `gm_pizzicato_strings` (2), `gm_orchestral_harp` (1), `gm_string_ensemble_1` (2), `gm_string_ensemble_2` (2), `gm_synth_strings_1` (3), `gm_synth_strings_2` (no FluidR3), `gm_choir_aahs` (2), `gm_voice_oohs` (2), `gm_synth_choir` (2), `gm_orchestra_hit` (2)
- Brass and reeds: `gm_trumpet` (0), `gm_trombone` (2), `gm_tuba` (0), `gm_muted_trumpet` (3), `gm_french_horn` (1), `gm_brass_section` (3), `gm_synth_brass_1` (1), `gm_synth_brass_2` (2), `gm_soprano_sax` (3), `gm_alto_sax` (2), `gm_tenor_sax` (no FluidR3), `gm_baritone_sax` (3), `gm_oboe` (2), `gm_english_horn` (2), `gm_bassoon` (1), `gm_clarinet` (3)
- Flutes: `gm_piccolo` (2), `gm_flute` (2), `gm_recorder` (3), `gm_pan_flute` (1), `gm_blown_bottle` (0), `gm_shakuhachi` (1), `gm_whistle` (0), `gm_ocarina` (0)
- Synth leads: `gm_lead_1_square` (2), `gm_lead_2_sawtooth` (3), `gm_lead_3_calliope` (3), `gm_lead_4_chiff` (2), `gm_lead_5_charang` (1), `gm_lead_6_voice` (2), `gm_lead_7_fifths` (no FluidR3), `gm_lead_8_bass_lead` (3)
- Synth pads: `gm_pad_new_age` (3), `gm_pad_warm` (3), `gm_pad_poly` (2), `gm_pad_choir` (0), `gm_pad_bowed` (no FluidR3), `gm_pad_metallic` (2), `gm_pad_halo` (1), `gm_pad_sweep` (2)
- Synth effects: `gm_fx_rain` (0), `gm_fx_soundtrack` (0), `gm_fx_crystal` (4), `gm_fx_atmosphere` (3), `gm_fx_brightness` (3), `gm_fx_goblins` (0), `gm_fx_echoes` (0), `gm_fx_sci_fi` (0)
- Around the world: `gm_sitar` (1), `gm_banjo` (0), `gm_shamisen` (1), `gm_koto` (0), `gm_kalimba` (1), `gm_bagpipe` (no FluidR3), `gm_fiddle` (3), `gm_shanai` (1)
- Drums and noises: `gm_timpani` (2), `gm_agogo` (3), `gm_woodblock` (3), `gm_taiko_drum` (1), `gm_melodic_tom` (3), `gm_synth_drum` (3), `gm_reverse_cymbal` (3), `gm_guitar_fret_noise` (3), `gm_breath_noise` (0), `gm_seashore` (3), `gm_bird_tweet` (0), `gm_telephone` (3), `gm_helicopter` (2), `gm_applause` (3), `gm_gunshot` (3)
