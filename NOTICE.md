# Notices

rekodo is a derivative work of [Strudel](https://codeberg.org/uzu/strudel), including superdough, its audio engine. Like Strudel, it is licensed under AGPL-3.0-or-later. The full text is in [LICENSE](LICENSE).

rekodo is a separate project and is not affiliated with or endorsed by Strudel or TidalCycles.

## Strudel

These notices are taken from the files that rekodo is based on. Each Rust file repeats the ones that apply to it.

```
Copyright (C) 2022 Strudel contributors - see <https://codeberg.org/uzu/strudel>
Copyright (C) 2024 Strudel contributors - see <https://codeberg.org/uzu/strudel>
Copyright (C) 2025 Strudel contributors - see <https://codeberg.org/uzu/strudel>
Copyright (C) 2023 Rohan Drape and strudel contributors (Euclidean rhythms)

This program is free software: you can redistribute it and/or modify it under the terms of the GNU Affero General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU Affero General Public License for more details. You should have received a copy of the GNU Affero General Public License along with this program.  If not, see <https://www.gnu.org/licenses/>.
```

What rekodo changed, in December 2026: the parts below were rewritten in Rust for offline rendering. Later changes are in the git history.

| rekodo | Strudel source |
| --- | --- |
| `src/pattern.rs`, `src/signal.rs`, `src/functions.rs`, `src/controls.rs` | `packages/core` |
| `src/mini.rs` | `packages/mini` |
| `src/scales.rs`, `src/scales.txt` | `packages/tonal` |
| `src/voice.rs`, `src/source.rs`, `src/dsp.rs`, `src/modulate.rs`, `src/mixer.rs` | `packages/superdough` |
| `gm.mjs`, `playground/gm.mjs` | `packages/soundfonts/gm.mjs`, copied, with a comment added at the top |

## Work that Strudel builds on

rekodo reimplements parts of Strudel that were themselves adapted from other projects:

- Reverb impulse response: reverbGen, Copyright 2014 Alan deLespinasse, [Apache License 2.0](http://www.apache.org/licenses/LICENSE-2.0). Rewritten in Rust.
- `coarse`, `crush`, `shape` and `vowel`: [WebDirt](https://github.com/dktr0/WebDirt)
- `stretch`: [phaze](https://github.com/olvb/phaze), Unlicense
- Ladder filter: [webaudioworklet-wasm](https://github.com/TheBouteillacBear/webaudioworklet-wasm)
- `zzfx` sounds: [ZzFX](https://github.com/KilledByAPixel/ZzFX), MIT, Copyright (c) 2019 Frank Force
- Scales and chords: [tonal](https://github.com/tonaljs/tonal), MIT, Copyright (c) 2015 danigb
- Chord voicings: tonal's voicing dictionary, MIT, Copyright (c) 2020 felixroos

The MIT license, for the three projects above that use it:

```
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Audio file readers

- `src/mp3.rs` is [minimp3](https://github.com/lieff/minimp3) by lieff, rewritten in Rust. Its authors released it into the public domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
- `src/vorbis.rs` was written from the [Vorbis I specification](https://xiph.org/vorbis/doc/Vorbis_I_spec.html) and the FLAC reader in `src/decode.rs` from [RFC 9639](https://www.rfc-editor.org/rfc/rfc9639). The way `src/vorbis.rs` hands out the codes of a codebook follows [stb_vorbis](https://github.com/nothings/stb) by Sean Barrett, which is in the public domain.

## browser_wasi_shim

`playground/wasi/` is [browser_wasi_shim](https://github.com/bjorn3/browser_wasi_shim), used under the MIT license in [playground/wasi/LICENSE-MIT](playground/wasi/LICENSE-MIT).
