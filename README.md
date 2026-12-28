<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="playground/rekodo_dark.svg">
    <img src="playground/rekodo_light.svg" width="308" alt="rekodo">
  </picture>
</h1>

rekodo renders [Strudel](https://strudel.cc) scores to WAV files. When you edit a score, it reuses the previous render and only computes the notes that changed.

### [Open the playground](https://osjupiter.github.io/rekodo/)

Write a score, play it, move the sliders and save the WAV, all in your browser. There is nothing to install, and nothing runs on a server: it is the same code, compiled to WebAssembly.

**Looking for sounds?** [docs/samples.md](docs/samples.md) shows where to get samples, with code to paste and what the licenses allow, and the [sound index](docs/sound-index.md) lists every name that is ready to use. If you are an AI agent writing a score, read these two first.

There is also a command line version ([install](#install)):

```
$ rekodo examples/uzu.js uzu.wav      # 44 bars, 94 seconds, 3302 notes
3302 notes rendered, 2.6 s

$ rekodo examples/uzu.js uzu.wav      # after changing one note of the hook
10 notes rendered, 0.7 s
```

(Shortened.)

## What it is for

rekodo is meant to be a DAW you can use together with an AI. The project is a text file, the mixdown is one command, and everything in between can be read, changed and checked by either of you.

- **Export is the main feature.** The result of every run is a finished WAV file. Stems, single instruments and a plain list of notes come from the same command.
- **Quick iterations.** Writing music with an AI means many small edits. Most of them take around a second or less to render, even in a dense song.
- **Repeatable results.** The same score gives the same notes every time, random patterns included, so a difference you hear comes from the edit.
- **Clear errors.** An unsupported function stops the render with its name and line number instead of being skipped.

## Strudel and rekodo

Strudel is a live coding instrument. You play it: the code changes while the music runs, and it runs in any browser with nothing to install. rekodo cannot do that and does not try to. It exists because Strudel's language is a very good way to write music down, and it takes the same scores in a different direction.

| | Strudel | rekodo |
| --- | --- | --- |
| Made for | Performing and improvising live | Producing and exporting finished audio |
| Sound is computed | As it plays | Before it plays |
| Dense songs | Have to keep up with the clock | Take longer to render, then play like any audio file |
| After an edit | You hear it right away, in time with the music | You get a new file, reusing the previous render |

If you want to jam, perform or learn, use Strudel. If a song has grown too heavy to play live, or you need it as a file, rekodo may help. Songs can move both ways, because there is no rekodo dialect: a score that runs here can be pasted into strudel.cc.

rekodo is a reimplementation in Rust, with no crate dependencies: a small JavaScript interpreter, the pattern engine and mini-notation, and the superdough synth, samplers and effects. It covers a large part of Strudel but not all of it.

## Install

The [playground](https://osjupiter.github.io/rekodo/) needs no installation.

For the command line version, you need a recent stable [Rust](https://rustup.rs) toolchain (edition 2024).

```
git clone https://github.com/osjupiter/rekodo
cd rekodo
cargo install --path .
```

That is enough for songs that only use synths. Songs that use samples need a few programs on your `PATH`:

| If the song uses | You also need |
| --- | --- |
| Local audio files | `ffmpeg` |
| Drum machines, or samples from a URL | `ffmpeg`, `curl` |
| Soundfonts (`gm_*`) | `ffmpeg`, `python3` |

Samples are downloaded the first time a song needs them. rekodo is developed on Linux. The soundfont downloader does not work on Windows outside WSL.

## Usage

```
rekodo examples/small.js out.wav
```

The output is 48 kHz, 24-bit stereo, with two extra seconds for the tail. The length comes from `--bars`, then `const bars = <bars>` in the score, then the total of `arrange(...)`, and defaults to 16 bars.

| Option | Effect |
| --- | --- |
| `--bars BARS` | Set the length in bars |
| `--only NAME,...` | Render only these sounds |
| `--mute NAME,...` | Leave these sounds out |
| `--stem DIR` | Also write one WAV per sound into `DIR` |
| `--range BAR:COUNT` | Update only the notes starting in this range. Run again without it to finish the rest |
| `--strudel FILE` | Write a single score to paste into strudel.cc, with local audio files embedded |
| `--notes FILE` | Write the list of notes instead of audio |

`NAME` is the sound name in lower case, including the bank: `sawtooth`, `rolandtr808_bd`.

## Samples inside the score

A sample can live in the score itself, as a `data:` URI. The song is then one self-contained text file that you can paste into a chat, a gist or strudel.cc, and nothing has to be downloaded to play it.

```js
samples({ gen: { a3: 'data:audio/wav;base64,UklGR...' } })

note("<[a3 c4 e4 g4] [f3 a3 c4 e4]>*2").s("gen")
  .lpf(sine.range(800, 3500).slow(4)).delay(.4).room(.4)
```

It behaves like any other sample, so you can pitch it, chop it, reverse it and put effects on it. rekodo decodes the audio once and keeps it. After that, trying another filter or reverb only renders the notes that use it, however long the pasted data is.

[`examples/uzu.js`](examples/uzu.js), the song the browser version opens with, carries all of its koto, taiko and percussion recordings this way. To hear it: `rekodo examples/uzu.js uzu.wav`

You don't have to work with base64 by hand. Keep audio files next to the score, refer to them by name while you work, and embed them at the end:

```js
samples({ koto: { a3: 'koto_a3.wav' } })
```

```
rekodo song.js --strudel song_for_strudel.js
```

## Benchmarks

| Song | Audio | Notes | First render |
| --- | ---: | ---: | ---: |
| `examples/small.js`: drums, bass, melody | 17 s | 136 | 0.14 s |
| `examples/uzu.js`: full arrangement with 18 pasted recordings, ducking, reverb | 94 s | 3302 | 2.6 s |

Rendering `examples/uzu.js` again after one edit:

| Edit | Notes removed + added | Time |
| --- | ---: | ---: |
| Nothing changed | 0 | 0.6 s |
| One note of the hook | 10 | 0.7 s |
| Drum volume | 1100 | 0.8 s |
| Shamisen volume | 352 | 0.8 s |
| Bass volume | 948 | 1.0 s |
| Shakuhachi volume | 48 | 1.0 s |
| Koto volume | 336 | 1.2 s |

Median wall time of 5 runs, December 2026, on a cloud VM with 4 cores of an Intel Xeon at 2.30 GHz, running Linux. Samples were already downloaded and decoded, and the shamisen and shakuhachi that the score computes were already cached. "First render" starts with no previous mix. The very first run of `examples/uzu.js`, with nothing cached at all, took about 6 seconds. These are rekodo's own times, not a comparison with Strudel.

## How the cache works

rekodo does not store a rendered clip for each note. It stores the **last mix** and the **list of notes that went into it**.

1. Running the score produces a flat list of notes: start time, duration and every parameter, with all patterns already resolved.
2. That list is compared with the one from the previous run.
3. Notes that disappeared are rendered again and *subtracted* from the stored mix. New notes are rendered and *added*. Everything else is left alone.

This works because mixing is addition, and because delay and reverb are linear: removing a note's input also removes its echoes. A note whose parameters change counts as one note removed and one added.

Because the comparison is made on resolved notes, there is no dependency tracking and nothing for you to annotate. Renaming a variable or rewriting a pattern into an equivalent one costs nothing. The browser version feels reactive when you drag a slider, but it simply runs the whole score again on every change. The cache is what makes that fast.

Some parts cannot be handled by adding and subtracting:

- **Ducking and the DJ filter** change over time for a whole orbit. The orbit's mix is cached *before* them, and they are applied on every run.
- **Notes that read from a bus**, and any processing on the master output, are recomputed on every run.
- **Large edits.** If the difference is as big as the song itself, the old mix is dropped and the song is rendered from scratch.
- **Tempo and length.** Changing either one renders the whole song again.
- **Delay or reverb settings that change mid-song.** Such an orbit gets its own mix, which is rendered again whenever those settings are edited. If the settings stay constant, editing them only touches the notes that use them.

Three smaller caches sit around this one: identical notes within a run are rendered once, downloaded and decoded samples are kept, and so are the results of slow functions in the score, such as code that builds a waveform.

Adding and subtracting leaves a tiny rounding error. After six different edits to `examples/uzu.js` in a row, the file differed from a clean render by at most -138 dB.

The cache lives in `cache/` in the current directory, with a separate mix for each output file name, so keep using the same name to benefit from it. Soundfonts go into `sounds/`. Both folders can get large, and both are safe to delete.

## Running untrusted scores

Scores run in rekodo's own interpreter, which has no way to start programs or write files of its choosing. A score can still make rekodo download URLs and read local audio files.

## Browser version

The playground keeps your score in the browser and exports it as WAV or as a single `.js` file for strudel.cc. Drop an audio file on the score to paste it in. Long byte strings are shown as short tags, so a score full of recordings stays easy to read.

`playground/` is a static page. Serve the folder from any web host, or locally:

```
python3 -m http.server -d playground
```

After changing the Rust code, rebuild it with:

```
rustup target add wasm32-wasip1
bash playground/build.sh
```

Every push to `main` that changes `playground/` is deployed to GitHub Pages.

## Development

```
cargo build --profile fast   # faster builds, slightly slower output
bash tests/run.sh            # compare with the real Strudel
```

The test script runs the same scores through Strudel's own packages and rekodo, and compares the note lists and the audio. It also checks that incremental renders match full ones. It needs `node`, `bun`, `ffmpeg`, `curl`, and `python3` with `numpy`.

## License

[AGPL-3.0-or-later](LICENSE).

rekodo is a derivative work of [Strudel](https://codeberg.org/uzu/strudel) and superdough, Copyright (C) 2022 Strudel contributors, which use the same license. It is an independent project, not affiliated with Strudel. [NOTICE.md](NOTICE.md) lists which files come from where, along with the other projects this code builds on.

The recordings pasted into `examples/uzu.js` are CC0. [Their sources are listed here](examples/uzu_samples.md). No other third-party samples are included. rekodo downloads them from the same places Strudel does, and each has its own license, so check it before you publish a song.
