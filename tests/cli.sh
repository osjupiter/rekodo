# Does a wrong command line or score end with a message, instead of a crash or a wrong file?  bash cli.sh REKODO_FOLDER
R=$(realpath ${REKODO:-$1/target/release/rekodo}); T=$(mktemp -d); cd $T; n=0; bad=0
echo 'note("c4").s("sine")' > a.js; echo 'setcps(0); s("sine")' > tempo.js; echo 's("sine").release(1e12)' > release.js; echo 's("sine").room(1).roomsize(1e9)' > room.js; printf 'const tailSeconds = 2\ns("sine")' > tail.js
# exit code | text in the message | arguments
while IFS='|' read -r code text args; do n=$((n+1)); o=$(timeout 20 "$R" $args 2>&1); c=$?; [ $c = $code ] && [[ $o == *"$text"* ]] || { bad=$((bad+1)); echo "FAIL cli: $args (exit $c) ${o:0:200}"; }; done <<'K'
0|1 rendered|a.js a.wav --bars 1
0|2 bars|--nagasa 2 a.js a.wav
0|usage:|--help
0|rekodo |--version
1|unknown option --bras|a.js a.wav --bras 4
1|--bars needs a value|a.js a.wav --bars
1|--bars abc|a.js a.wav --bars abc
1|--bars 0|a.js a.wav --bars 0
0|1.5 s of tail|a.js a.wav --bars 1 --tail 1.5
0|2.0 s of tail|tail.js a.wav --bars 1
1|--tail -1|a.js a.wav --tail -1
1|--tail 9999|a.js a.wav --tail 9999
1|--range foo|a.js a.wav --range foo
1|too many files|a.js a.wav b.wav
1|the song has no sin. It has sine|a.js a.wav --only sin
0|the song has no sin. It has sine|a.js a.wav --mute sin
1|cannot write no/a.wav|a.js no/a.wav
1|cannot write no/a|a.js --notes no/a
1|tempo|tempo.js a.wav
1|release|release.js a.wav
1|roomsize|room.js a.wav
K
[ $bad = 0 ] && echo "$n command lines: pass"; rm -rf "$T"
