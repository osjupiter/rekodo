# rekodo

[Strudel](https://strudel.cc) の譜面を、先に計算して音のファイルにする道具。

ブラウザで重くなる曲でも、途切れずに聴ける。
計算した音は1音ずつ取っておくので、譜面を少し直しただけなら、変わった音だけを作り直す。

譜面はふつうの Strudel の JavaScript のまま。rekodo 専用の書き方はない。

## 入れる

Rust、ffmpeg、curl、python3 がいる。

```
cargo install --path .
```

## 使う

```
rekodo rei/chiisai.js 出力.wav
```

| 書き方 | すること |
| --- | --- |
| `rekodo 曲.js 出力.wav` | 音のファイルにする |
| `--dake 音の名前,…` | その音だけ鳴らす |
| `--nuku 音の名前,…` | その音を抜く |
| `--stem フォルダ` | 楽器ごとのファイルも出す |
| `--saki 小節:長さ` | その範囲で始まる音だけ先に直す。続けて `--saki` なしで動かすと、残りだけ計算する |
| `--nagasa 小節数` | 長さを決める |
| `rekodo 曲.js --strudel 出力.js` | strudel.cc に貼れる1本にする |
| `rekodo 曲.js --ichiran 出力` | 音の一覧を書き出す |

長さは、譜面の `const nagasa` か `arrange` から読む。

いまいるフォルダに、`cache/`（計算した音）と `sozai/`（取ってきた音の素材）ができる。
どちらも消していい。次に使うときに作り直す。

譜面の JavaScript は、rekodo の中の小さな処理系で動かす。
ファイルを書いたり、ほかのプログラムを動かしたりする命令は、譜面からは使えない。

## ブラウザで使う

`asobiba/` は、同じ rekodo を wasm にして、ブラウザの中だけで動かすページ。サーバーでの計算はない。
どこかの静的なページ置き場に、フォルダごと置けば動く。手元で試すときは `python3 -m http.server -d asobiba` 。

作り直すときは `bash asobiba/tsukuru.sh` 。

## 直しながら試す

```
cargo build --profile haya
```

少し直しただけなら数秒で終わる。できあがりの速さは、ふつうの `--release` より1割くらい遅い。

## 本物と比べる

```
bash tesuto/yaru.sh
```

本物の Strudel と、音符の一覧と音を比べる。node と bun と numpy もいる。

## ライセンス

AGPL-3.0-or-later。音の作り方と楽器の一覧（`gm.mjs`）は Strudel と superdough をもとにしている。どちらも AGPL。

音の素材は入っていない。使うときに、Strudel と同じ配布元から取ってくる。素材のライセンスは、それぞれの配布元で確かめること。
