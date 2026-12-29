# Runs every comparison with the real Strudel:  bash tests/run.sh [WORK_FOLDER]   (needs node, bun, ffmpeg, python3 and numpy)
#   1. patterns.txt    the same list of notes for every score?
#   2. audio.txt       the same sound for every control? (sounds with random numbers are judged by level and tone)
#   3. incremental.sh  the same sound from an incremental render and a full one?
#   4. random_js.mjs   the same answers as node for randomly generated JavaScript?
#   5. fonts.sh        can a soundfont be added, also when index.txt has a blank line?
#   6. lazy.sh         the same sound when the sounds of a score are put off until a note needs them?
#   7. decode.sh       do audio files give the same samples as in ffmpeg, and do damaged ones do no harm?
#   8. cli.sh          does a wrong command line or score give a message instead of a wrong file?
# Ends with an error if anything differs
H=$(cd "$(dirname "$0")/.."; pwd); W=${1:-/tmp/rekodo_tests}; mkdir -p "$W"; cp "$H"/tests/*.mjs "$H"/tests/audio.sh "$H"/tests/package.json "$W"/
cd "$H" && cargo build --release -q && cd "$W" && { [ -d node_modules ] || bun install --silent; } || exit 1
L="$W/results.txt"; : > "$L"
# Shows the lines worth reading, and keeps them for the verdict. A part that says nothing at all has failed too
part() { local name=$1 filter=$2 o; shift 2; o=$("$@" 2>&1 | grep -E "$filter"); [ -n "$o" ] || o="$name: FAIL, no result"; echo "$o" | tee -a "$L"; }
part notes 'FAIL|Strudel:|rekodo:|lines match' node check_notes.mjs "$H"
part audio 'FAIL|lines pass|made no sound|panicked' bash audio.sh "$H"
part incremental 'pass|FAIL' bash "$H/tests/incremental.sh" "$H"
part soundfont 'soundfont' bash "$H/tests/fonts.sh" "$H"
part lazy 'lazy' bash "$H/tests/lazy.sh" "$H"
part decode 'FAIL|crash|result' bash "$H/tests/decode.sh" "$H"
part cli 'pass|FAIL' bash "$H/tests/cli.sh" "$H"
random() { seq 1 24 | xargs -P4 -I{} node random_js.mjs "$H" 3 {} | sort | uniq -c; }
part random 'differ|does not run|seed' random
if grep -qE 'FAIL|failed: |made no sound|panicked|does not run|(^|[^0-9])[1-9][0-9]* (of [0-9]+ random programs )?differ' "$L"; then echo 'Some tests FAILED'; exit 1; fi; echo 'All tests passed'
