<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="playground/rekodo_dark.svg">
    <img src="playground/rekodo_light.svg" width="308" alt="rekodo">
  </picture>
</h1>

**An incremental audio renderer for [Strudel](https://strudel.cc/), written in Rust.**

Render Strudel code to WAV in your browser or from the command line. For most edits, rekodo reuses the previous mix and re-renders only the notes affected by the edit.

In a [browser benchmark](#benchmarks), changing the volume of one instrument in a 94-second track took **1.9 seconds** to export with rekodo and **61 seconds** with Strudel.

[Open the playground](https://osjupiter.github.io/rekodo/) · [Install the CLI](#install) · [Check compatibility](#strudel-compatibility) · [How it works](#how-the-cache-works)

## Quick start

Open the [playground](https://osjupiter.github.io/rekodo/) and press play. The demo track, [uzu.js](examples/uzu.js), includes recordings of koto, taiko, and other percussion. Try adjusting an instrument's volume during playback. rekodo renders the bars around the playhead first, so you can hear the change before the full track is ready.

The playground runs the same Rust renderer as the CLI, compiled to WebAssembly. All rendering happens locally in your browser. You can download the mix as a WAV file or save the score as a single JavaScript file for strudel.cc.

Your AI can work on the score with you: press Connect AI in the playground and paste the text it gives you. The AI needs a shell with curl and openssl, or the [MCP server](mcp/README.md).

### Install

Download the file for your system from the [latest release](https://github.com/osjupiter/rekodo/releases/latest). You don't need Rust to run it.

| System | File name ends in |
| --- | --- |
| Windows | `x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon | `aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux, Intel or AMD | `x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM | `aarch64-unknown-linux-gnu.tar.gz` |

Unpack it, open a terminal in the unpacked folder, and render the included example. On Windows, type `.\rekodo` instead of `./rekodo`.

```sh
./rekodo examples/small.js out.wav
```

To run `rekodo` from any folder, as in the examples below, move the program to a folder on your `PATH`.

The programs are not signed, so your system may block the first run.

- **Windows.** Choose **More info**, then **Run anyway**.
- **macOS.** Run `xattr -d com.apple.quarantine rekodo` in the unpacked folder.

The Linux programs need glibc 2.34 or later, such as Ubuntu 22.04 or Debian 12. On older systems, [build from source](#build-from-source).

### First edits

Edit the score and run the last command again. **Keep the same output filename** so rekodo can reuse the cached mix.

The CLI runs without a browser or an audio device, so you can use it in scripts, CI jobs, and AI-assisted workflows. It reads WAV, FLAC, MP3, and Ogg Vorbis files by itself. Two other programs are needed only in these cases.

| Sample source | Required tool |
| --- | --- |
| Drum machines, SoundFonts (`gm_*`), or remote URLs | `curl`, which Windows and macOS already include |
| Audio files in other formats, such as M4A | `ffmpeg` |

rekodo downloads remote samples on first use. Development takes place on Linux.

## Why rekodo?

I built rekodo while working on tracks that ran for several minutes and layered dozens of vocal and instrumental parts. I often used AI to help write the arrangements. After each small edit, I wanted to hear how the part sounded in the full mix.

As the tracks grew, playback in Strudel started to stutter, and sometimes the browser tab froze. Exporting to WAV let me hear the full arrangement, but I had to wait for the entire track to render every time I changed a single note.

Moving the export to the command line didn't solve this. Strudel's audio engine is built on the browser's Web Audio API, so running it from a script means installing Node.js and a headless browser or another Web Audio implementation. The export stays slow, too. In the [benchmark](#command-line-renderers) below, it takes about a minute for a 94-second track, and about as long again after a small edit. I wanted a single program that I could run from a script and that only renders what changed.

Strudel is designed for live coding. It synthesizes audio in real time so you can improvise and hear changes in sync with the music. For arranging and mixing, I wanted to jump straight to the chorus, adjust a part, and hear the result in context.

rekodo renders audio ahead of playback. It saves the mix between edits and updates it incrementally. You can also export individual instruments, generate stems, or inspect the notes a pattern produces.

## Strudel compatibility

rekodo implements a subset of Strudel in Rust, with no external crate dependencies. It includes a JavaScript interpreter, a pattern engine, a mini-notation parser, and an implementation of superdough's synths, samplers, and effects.

- **From Strudel to rekodo.** If a score calls an unsupported function, rendering stops with an error that identifies the function and line number.
- **From rekodo to Strudel.** rekodo uses Strudel syntax without adding its own dialect. Paste your score into [strudel.cc](https://strudel.cc/). If it references local audio files, [embed them first](#samples-inside-the-score).

Strudel is a good fit for live performance, improvisation, and controlling external instruments or software over MIDI or OSC. Its tutorials and visualizations also make it a good place to learn the language.

## Usage

```sh
rekodo examples/uzu.js uzu.wav
```

The CLI writes a 48 kHz, 24-bit stereo WAV file. After the last bar, the file goes on until reverbs and echoes have faded out, for up to 60 seconds. To set this length yourself, use `--tail SECONDS`, or write `const tailSeconds = <seconds>` in the score. To determine the track length, rekodo uses the first available value in this order.

1. The `--bars` argument
2. A `const bars = <bars>` declaration in the score
3. The total duration of `arrange(...)` in bars
4. A default of 16 bars

| Option | Description |
| --- | --- |
| `--bars BARS` | Set the track length in bars. |
| `--only NAME,...` | Render only the specified sounds. |
| `--mute NAME,...` | Exclude the specified sounds. |
| `--stem DIR` | Also write a separate WAV file for each sound to `DIR`. |
| `--range BAR:COUNT` | Update only notes that start within the specified bars. Run again without this option to update the rest of the track. |
| `--strudel FILE` | Export a Strudel score with local audio files embedded. |
| `--notes FILE` | Write the resolved note list instead of rendering audio. |
| `--analyze BARS` | Print loudness, peaks, balance and stereo width as JSON, for the song, its parts and each sound. Use `all`, or bars such as `9-16`. See [mixing](docs/mixing.md). |

Use lowercase sound names, including the bank name where applicable, such as `sawtooth` or `rolandtr808_bd`.

### Samples inside the score

Keep audio files alongside your score while you work. Reference each file by name.

```js
samples({ koto: { a3: 'koto_a3.wav' } })
```

When you're ready to share the track, bundle the score and its local samples into one file.

```sh
rekodo song.js --strudel song_for_strudel.js
```

Each embedded sample is a `data:` URI. You can pitch, slice, reverse, and process it like any other sample. rekodo caches the decoded audio so it doesn't have to decode it again when you adjust an effect.

In the playground, drop an audio file onto the editor to embed it. The editor collapses long data URIs into short labels to keep the code readable.

See the [sample guide](docs/samples.md) for sources, licensing information, and code examples. The [sound index](docs/sound-index.md) lists the available sound names. Both are useful references for AI agents writing scores.

## Benchmarks

### WAV export time

These results measure the time from clicking **Export to WAV** to receiving the finished file in the same browser on the same machine. Each first export starts with a freshly opened page.

| Track | Export | Strudel | rekodo |
| --- | --- | ---: | ---: |
| [Full track](examples/uzu.js) · 94 s, 3,302 notes | First export | 62 s | 15 s |
| Full track | After adjusting shamisen volume | 61 s | 1.9 s |
| 60-second recording with effects | First export | 4.8 s | 1.2 s |
| 60-second recording with effects | After adjusting the filter cutoff | 4.8 s | 0.9 s |
| [Short sketch](examples/small.js) · 17 s, 136 notes | First export | 1.3 s | 0.8 s |
| Short sketch | After one edit | 1.0 s | 0.2 s |

The shamisen edit involved 352 note removals and additions in total. The speedup depends on how much of the arrangement changes. Adjusting the master volume affects every note and takes about as long as a full render in the browser.

### Command-line renderers

These results measure the whole command, from start to finished WAV file, on one Linux cloud VM with two cores at 2.80 GHz. The edit changes the volume of one instrument.

| Track | Export | rekodo | [Rustel](https://github.com/tzfm/rustel) 0.1.14 | [strudel-render](https://github.com/BlairCurrey/strudel-render) 0.1.0 | [turdel](https://github.com/0xdhrv/turdel) 0.4.0 |
| --- | --- | ---: | ---: | ---: | ---: |
| [Full track](examples/uzu.js) · 94 s, 3,302 notes | First export | 5.2 s | Not supported | 64 s | Over 4 min |
| Full track | After adjusting shamisen volume | 0.8 s | Not supported | 62 s | — |
| [Short sketch](examples/small.js) with 44 bars · 94 s, 740 notes | First export | 0.45 s | 0.45 s | 11 s | 22 s |
| Short sketch with 44 bars | After one edit | 0.44 s | 0.45 s | 11 s | 22 s |

- **What they need.** rekodo and Rustel are native programs. strudel-render runs Strudel's own engine in headless Chrome and needs Node.js. turdel runs it in Node.js with a native Web Audio library.
- **Rustel** renders simple scores as fast as rekodo, but some scores that work in Strudel don't work in it. It can't play sounds made from bytes, such as samples embedded as `data:` URIs or audio that the score computes and passes to `URL.createObjectURL`. It renders the whole track after every edit.
- **Short edits.** The sketch is so quick to render that reusing the previous mix saves nothing.

### Incremental rendering performance

These measurements use `examples/uzu.js` in rekodo. **Time to hear the edit** measures how soon the updated audio reaches the playhead. **Full render** measures how long it takes to update the entire track. The CLI and browser ran on different machines.

| Edit | Notes removed + added | CLI | Browser · time to hear the edit | Browser · full render |
| --- | ---: | ---: | ---: | ---: |
| First render, cold cache | — | 5.0 s | 7.6 s | 17.6 s |
| No changes | 0 | 0.6 s | — | — |
| One note in the hook | 10 | 0.7 s | — | — |
| Shakuhachi volume | 48 | 0.9 s | 1.5 s | 4.0 s |
| Drum volume | 1,100 | 0.7 s | 1.7 s | 4.4 s |
| Taiko and bell volume | 479 | 1.0 s | 2.0 s | 7.2 s |
| Master volume | All notes | 2.2 s | 3.5 s | 19.0 s |

The first render includes decoding 18 embedded recordings and synthesizing the shamisen and shakuhachi from code in the score. Downloading drum samples adds time on first use.

### Effects on a long recording

Each test uses a single embedded recording with a filter, reverb, and distortion. The recording counts as one note, so changing an effect re-renders the entire recording. The playground switches to the updated audio at the current playback position, even halfway through a take.

| Operation | 30 s · CLI | 30 s · browser | 60 s · CLI | 60 s · browser |
| --- | ---: | ---: | ---: | ---: |
| First render | 0.25 s | 0.57 s | 0.41 s | 0.98 s |
| Filter cutoff (`lpf`) | 0.19 s | 0.52 s | 0.32 s | 0.82 s |
| Reverb amount (`room`) | 0.19 s | 0.54 s | 0.33 s | 0.82 s |
| Distortion (`distort`) | 0.20 s | 0.54 s | 0.33 s | 0.82 s |

In Strudel, a new per-note filter cutoff takes effect the next time the sample starts. Using `.chop(16)` lets the change take effect at the next slice. Orbit-wide settings such as reverb size, delay time, and the DJ filter can affect audio already playing when another sound starts on the same orbit. This description is based on the source code of `@strudel/core` 1.3.0 and `superdough` 1.4.0.

### Benchmark methodology

Measurements were taken in December 2026 with the same version of rekodo on both machines. Hardware differences contribute to the gap between CLI and browser timings.

- **Browser.** Chrome 159 on a Linux cloud VM with two logical cores. The comparison used strudel.cc as of December 28, 2026. Drum samples were already cached. Browser slider timings include a 90 ms debounce delay.
- **CLI.** Wall-clock time on a Linux cloud VM with four Intel Xeon cores at 2.30 GHz.
- **Command-line renderers.** Medians of three runs, except for the full track in strudel-render (one run each) and turdel (stopped after four minutes). Samples were already cached, and rekodo's mix and computed instruments were deleted before each first export. strudel-render ran with two jobs for the sketch and its default of one job for the full track, whichever was faster. Its drum samples came from their GitHub repositories. Rustel was built from commit `e748fb5` and loaded the same drum samples from a local server. Compared with rekodo, the median level per bar differed by less than 0.5 dB in Rustel and strudel-render. turdel's output was 2.8 dB quieter.
- **Runs.** The export comparison reports medians of five runs, except for the full track on strudel.cc (three runs). The rekodo-only tests also report medians of five runs, except for browser edits to `uzu.js` (three runs) and initial browser renders of long recordings (one run each). Timings varied by about 15% between batches. Mobile devices, Safari, and Firefox have yet to be tested.
- **Export settings.** Strudel used its defaults of 48 kHz and up to 1,024 voices. A single run with 128 voices also took 62 seconds for the full track. Strudel exported 16-bit audio ending at the last bar. rekodo exported 24-bit audio with an effect tail.
- **Inputs and output checks.** Both renderers used the same scores. Strudel loaded the long recording from a URL because embedding several megabytes of text slowed down its editor. Excluding the tail, the output durations matched. Audio levels differed by at most 1.5 dB per bar and by at most 0.5 dB for most bars.

## How the cache works

rekodo stores the **previous mix** and the **resolved note list** that produced it. It doesn't need a separate audio clip for every note.

1. Evaluate the entire score to resolve patterns into a flat list of notes, including their start times, durations, and parameters.
2. Compare the new list with the cached list. A note whose parameters changed counts as one removal and one addition.
3. Re-render the removed notes and **subtract** their audio from the cached mix. Render the new notes and **add** their audio to the mix.

Mixing is additive. With fixed settings, linear effects such as delay and reverb also allow rekodo to subtract a note's echoes and reverb tail along with the dry signal.

Because rekodo compares resolved notes, it doesn't need dependency tracking or annotations. Renaming a variable or rewriting a pattern without changing the resulting notes requires no new note rendering.

### When more work is needed

| Change or processing stage | What rekodo recomputes |
| --- | --- |
| Ducking or DJ filter | The affected orbit's mix is cached before these effects. Both effects run on every render. |
| Bus inputs or master processing | Notes that read from a bus and all master processing run on every render. |
| Large edits | When the difference is as large as the track itself, rekodo rebuilds the mix from scratch. |
| Tempo or track length | The entire track. |
| Delay or reverb settings that vary during a track | Editing those settings re-renders the affected orbit. With constant settings, only notes using the effect need updating. |

Within a render, rekodo synthesizes identical notes once. It also caches downloaded and decoded samples and the results of expensive functions in the score, such as waveform generators.

Repeated additions and subtractions introduce small rounding errors. After six consecutive edits to `examples/uzu.js`, the maximum difference from a clean render was −138 dB.

### Cache location

The CLI stores mixes in `cache/` under the current working directory, keyed by output filename. SoundFonts go in `sounds/`. Both directories can grow large and are safe to delete.

A downloaded file is never fetched again. If the file behind a URL has changed, delete `cache/` to get the new one.

## Running untrusted scores

A score can request downloads from URLs and read local audio files. Review unfamiliar scores before running them. The built-in interpreter cannot launch external programs or write to arbitrary files directly.

## Development

### Build from source

Install a recent stable [Rust toolchain](https://rustup.rs/) with support for the 2024 edition.

```sh
git clone https://github.com/osjupiter/rekodo
cd rekodo
cargo install --path .
```

### Browser version

The playground is a static site. To serve it locally, run the following command from the repository root.

```sh
python3 -m http.server -d playground
```

After changing the Rust code, rebuild the WebAssembly module to try the change locally. The published playground always builds its own from the source.

```sh
rustup target add wasm32-wasip1
bash playground/build.sh
```

Pushes to `main` that modify the playground, the examples, or the Rust code trigger a GitHub Pages deployment.

### Build and test

```sh
cargo build --profile fast
bash tests/run.sh
```

The `fast` profile reduces build time at the cost of some runtime performance. The test suite compares note lists and audio from rekodo and Strudel's own packages. It also checks that incremental renders match full renders.

Tests require Node.js, Bun, `ffmpeg`, `curl`, and Python 3 with NumPy.

## License

rekodo is licensed under [AGPL-3.0-or-later](LICENSE). It is a derivative work of [Strudel](https://codeberg.org/uzu/strudel) and superdough, copyright (C) 2022 Strudel contributors, both distributed under the same license. rekodo is an independent project and is not affiliated with Strudel.

See [NOTICE.md](NOTICE.md) for file provenance and third-party credits.

The recordings embedded in `examples/uzu.js` are [CC0](examples/uzu_samples.md). No other third-party samples are bundled. rekodo downloads additional samples from the same sources as Strudel. Check each sample's license before publishing your music.
