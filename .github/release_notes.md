rekodo renders [Strudel](https://strudel.cc/) scores to WAV from the command line. You don't need Rust to run these files.

| System | File |
| --- | --- |
| Windows | `…x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon (M1 or later) | `…aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `…x86_64-apple-darwin.tar.gz` |
| Linux, Intel or AMD | `…x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM | `…aarch64-unknown-linux-gnu.tar.gz` |

Unpack the file, open a terminal in the unpacked folder, and render the included example.

```sh
.\rekodo examples\small.js out.wav   # Windows
./rekodo examples/small.js out.wav   # macOS and Linux
```

The programs are not signed, so the system may warn you the first time.

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** run `xattr -d com.apple.quarantine rekodo` in the unpacked folder.

Drum machines, SoundFonts, and sounds from the web are downloaded with `curl`, which Windows and macOS already have. The Linux files need glibc 2.34 or later, for example Ubuntu 22.04 or Debian 12.

rekodo is licensed under AGPL-3.0-or-later. The source code of this version is attached below as **Source code**.
