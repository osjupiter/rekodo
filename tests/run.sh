# 本物のStrudelと比べるテストを全部やる:  bash tesuto/yaru.sh [作業フォルダ]   (node, bun, ffmpeg, python3 と numpy がいる)
#   1. kaku.txt  … 譜面ごとに、音符の一覧が同じか
#   2. oto.txt   … つまみごとに、音が同じか (乱数を使う音は、大きさと音色で見る)
#   3. sabun.sh  … 差分だけの作り直しが、ぜんぶの作り直しと同じ音か
#   4. detarame.mjs … でたらめに作ったJavaScriptの計算の答えが、本物(node)と同じか
H=$(cd "$(dirname "$0")/.."; pwd); W=${1:-/tmp/rekodo_tesuto}; mkdir -p "$W"; cp "$H"/tesuto/*.mjs "$H"/tesuto/oto.sh "$H"/tesuto/package.json "$W"/
cd "$H" && cargo build --release -q && cd "$W" && { [ -d node_modules ] || bun install --silent; } && node tesuto.mjs "$H" | tail -n +2; bash oto.sh "$H" | grep -v ○; bash "$H/tesuto/sabun.sh" "$H" | tail -1; seq 1 24 | xargs -P4 -I{} node detarame.mjs "$H" 3 {} | sort | uniq -c
