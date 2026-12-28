# Runs every comparison with the real Strudel:  bash tests/run.sh [WORK_FOLDER]   (needs node, bun, ffmpeg, python3 and numpy)
#   1. patterns.txt    the same list of notes for every score?
#   2. audio.txt       the same sound for every control? (sounds with random numbers are judged by level and tone)
#   3. incremental.sh  the same sound from an incremental render and a full one?
#   4. random_js.mjs   the same answers as node for randomly generated JavaScript?
#   5. fetch_sounds.sh  can a new sound still be added after an unknown name?
H=$(cd "$(dirname "$0")/.."; pwd); W=${1:-/tmp/rekodo_tests}; mkdir -p "$W"; cp "$H"/tests/*.mjs "$H"/tests/audio.sh "$H"/tests/package.json "$W"/
cd "$H" && cargo build --release -q && cd "$W" && { [ -d node_modules ] || bun install --silent; } && node check_notes.mjs "$H" | tail -n +2; bash audio.sh "$H" | grep -v '  ok '; bash "$H/tests/incremental.sh" "$H" | grep difference; bash "$H/tests/fetch_sounds.sh" "$H"; seq 1 24 | xargs -P4 -I{} node random_js.mjs "$H" 3 {} | sort | uniq -c
