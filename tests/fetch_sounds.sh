# An unknown name used to leave a blank line in index.txt, and after that no new sound could be added:  bash fetch_sounds.sh REKODO_FOLDER
F=$(realpath $1)/fetch_sounds.py; T=$(mktemp -d); mkdir -p $T/cache $T/sounds; cd $T; echo > sounds/index.txt
ffmpeg -v error -f lavfi -i sine=440:d=0.1 beep@69.wav && python3 $F sounds $T/beep@69.wav > /dev/null
grep -q '^beep sample 0 127 69 ' sounds/index.txt && ! grep -q '^$' sounds/index.txt && echo "new sounds after a blank line: pass" || echo "new sounds after a blank line: FAIL"; rm -rf "$T"
