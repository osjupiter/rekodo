# Can a soundfont be added with nothing but curl on the PATH, also when an older version left a blank line in index.txt?  bash fonts.sh REKODO_FOLDER   (downloads one)
R=$(realpath ${REKODO:-$1/target/release/rekodo}); T=$(mktemp -d); mkdir -p $T/sounds $T/bin; ln -s "$(which curl)" $T/bin/curl; cd $T; echo > sounds/index.txt
echo 'note("c4").s("gm_flute")' > 1.js; PATH=$T/bin "$R" 1.js 1.wav --bars 1
grep -q '^gm_flute font ' sounds/index.txt && ! grep -q '^$' sounds/index.txt && [ -s 1.wav ] && echo "soundfont: pass" || echo "soundfont: FAIL"; rm -rf "$T"
