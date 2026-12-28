# rekodo

An offline renderer for [Strudel](https://strudel.cc). It reads an ordinary Strudel score and writes a WAV file, and when you edit the score it only recomputes the notes that changed.

**[Try it in your browser](https://osjupiter.github.io/rekodo/)**: the same code compiled to WebAssembly, with nothing running on a server.

```
$ rekodo song.js song.wav      # 32 bars, 909 notes
909 notes rendered, 1.1 s

$ rekodo song.js song.wav      # after changing the sound of one bar
10 notes rendered, 0.2 s
```

(Shortened and translated. The tool's messages, the browser version's UI and the source comments are in Japanese.)

## Why

Strudel synthesizes everything live in the browser, so a dense song can stutter, and there is no timeline to seek on. rekodo computes the whole song ahead of time:

- **No dropouts.** Heavy songs take longer to render, but they always play back cleanly.
- **Edits are cheap.** The cost of a re-render depends on what you changed, not on how long the song is.
- **Same score, both places.** There is no rekodo dialect. A score that runs here can be pasted into strudel.cc.
- **Repeatable.** Randomness is seeded the way Strudel does it, so the same score gives the same notes every time.

rekodo is a reimplementation in Rust, with no crate dependencies: a small JavaScript interpreter, the pattern engine and mini-notation, and the superdough synth, samplers and effects. It covers a large part of Strudel but not all of it. An unsupported function stops with its name and line number instead of being skipped.

## Install

You need a recent stable [Rust](https://rustup.rs) toolchain (edition 2024).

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
rekodo rei/chiisai.js out.wav
```

The output is 48 kHz, 24-bit stereo, with two extra seconds for the tail. The length comes from `--nagasa`, then `const nagasa = <bars>` in the score, then the total of `arrange(...)`, and defaults to 16 bars.

| Option | Effect |
| --- | --- |
| `--nagasa BARS` | Set the length in bars |
| `--dake NAME,...` | Render only these sounds |
| `--nuku NAME,...` | Leave these sounds out |
| `--stem DIR` | Also write one WAV per sound into `DIR` |
| `--saki BAR:COUNT` | Update only the notes starting in this range. Run again without it to finish the rest |
| `--strudel FILE` | Write a single score to paste into strudel.cc, with local audio files embedded |
| `--ichiran FILE` | Write the list of notes instead of audio |

`NAME` is the sound name in lower case, including the bank: `sawtooth`, `rolandtr808_bd`.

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

Times for `rei/naoshi.js` (32 bars, 74 seconds of audio, 909 notes) on 4 cores, with the samples already downloaded:

| Edit | Notes removed + added | Time |
| --- | ---: | ---: |
| First render | 909 | 1.1 s |
| Nothing changed | 0 | 0.1 s |
| Sound of one bar | 10 | 0.2 s |
| Bass distortion | 256 | 0.3 s |
| Reverb on the claps | 112 | 0.4 s |
| Replaced an audio file | 192 | 0.5 s |
| Filter on 7-voice chords | 64 | 0.7 s |

After all of these edits in a row, the file differed from a clean render by at most -132 dB.

The cache lives in `cache/` in the current directory, with a separate mix for each output file name, so keep using the same name to benefit from it. Soundfonts go into `sozai/`. Both folders can get large, and both are safe to delete.

## Running untrusted scores

Scores run in rekodo's own interpreter, which has no way to start programs or write files of its choosing. A score can still make rekodo download URLs and read local audio files.

## Browser version

`asobiba/` is a static page. Serve the folder from any web host, or locally:

```
python3 -m http.server -d asobiba
```

After changing the Rust code, rebuild it with:

```
rustup target add wasm32-wasip1
bash asobiba/tsukuru.sh
```

Every push to `main` that changes `asobiba/` is deployed to GitHub Pages.

## Development

```
cargo build --profile haya   # faster builds, slightly slower output
bash tesuto/yaru.sh          # compare with the real Strudel
```

The test script runs the same scores through Strudel's own packages and rekodo, and compares the note lists and the audio. It also checks that incremental renders match full ones. It needs `node`, `bun`, `ffmpeg`, `curl`, and `python3` with `numpy`.

## License

[AGPL-3.0-or-later](LICENSE).

rekodo is a derivative work of [Strudel](https://codeberg.org/uzu/strudel) and superdough, Copyright (C) 2022 Strudel contributors, which use the same license. It is an independent project, not affiliated with Strudel. [NOTICE.md](NOTICE.md) lists which files come from where, along with the other projects this code builds on.

No third-party samples are included. rekodo downloads them from the same places Strudel does, and each has its own license, so check it before you publish a song.
