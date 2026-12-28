rekodo renders [Strudel](https://strudel.cc/) scores to WAV from the command line. No Rust or other tools are needed to run it.

| System | File ends with |
| --- | --- |
| Windows (64-bit) | `x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon (M1 or later) | `aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux, Intel/AMD | `x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM | `aarch64-unknown-linux-gnu.tar.gz` |

Unpack the file, open a terminal in the unpacked folder, and render the included example.

```sh
./rekodo examples/small.js out.wav
```

The programs are not signed, so the system may warn you the first time.

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** run `xattr -d com.apple.quarantine rekodo` in the unpacked folder.

The Linux programs need glibc 2.35 or later (Ubuntu 22.04, Debian 12, or newer).

rekodo is licensed under AGPL-3.0-or-later. The source code of this version is attached below as **Source code**.
