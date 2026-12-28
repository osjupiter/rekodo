# Runs every comparison with the real Strudel:  bash tests/run.sh [WORK_FOLDER]   (needs node, bun, ffmpeg, python3 and numpy)
#   1. patterns.txt    the same list of notes for every score?
#   2. audio.txt       the same sound for every control? (sounds with random numbers are judged by level and tone)
#   3. incremental.sh  the same sound from an incremental render and a full one?
#   4. random_js.mjs   the same answers as node for randomly generated JavaScript?
#   5. fonts.sh        can a soundfont be added, also when index.txt has a blank line?
#   6. lazy.sh         the same sound when the sounds of a score are put off until a note needs them?
#   7. decode.sh       do audio files give the same samples as in ffmpeg, and do damaged ones do no harm?
H=$(cd "$(dirname "$0")/.."; pwd); W=${1:-/tmp/rekodo_tests}; mkdir -p "$W"; cp "$H"/tests/*.mjs "$H"/tests/audio.sh "$H"/tests/package.json "$W"/
cd "$H" && cargo build --release -q && cd "$W" && { [ -d node_modules ] || bun install --silent; } && node check_notes.mjs "$H" | tail -n +2; bash audio.sh "$H" | grep -v '  ok '; bash "$H/tests/incremental.sh" "$H" | grep difference; bash "$H/tests/fonts.sh" "$H" 2>/dev/null; bash "$H/tests/lazy.sh" "$H"; bash "$H/tests/decode.sh" "$H" | grep -E "FAIL|crash|result"; seq 1 24 | xargs -P4 -I{} node random_js.mjs "$H" 3 {} | sort | uniq -c
