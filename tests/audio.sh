# 音のつまみを1つずつ、本物のStrudelの音と比べる:  bash oto.sh rekodoのフォルダ [行番号…]
H=$(realpath $1); F=$H/tesuto/oto.txt; shift; K=$(cd "$(dirname "$0")"; pwd); D=${*:-$(seq $(wc -l < $F))}; export K F H; mkdir -p /tmp/oto
echo $D | tr ' ' '\n' | xargs -P 4 -I{} bash -c 'i={}; rm -f /tmp/oto/$i.*; cd $K; timeout 60 bun oto.mjs $F $i 2>&1 | grep "^[0-9]\+ "; [ -f /tmp/oto/$i.hon.wav ] || echo "$i 本物が鳴らない"; cd $H; sed -n "${i}p" $F | sed "s/^[^|]*| //" > /tmp/oto/$i.js; timeout 60 target/release/rekodo /tmp/oto/$i.js /tmp/oto/$i.rekodo.wav --nagasa 2 2>&1 | grep -v "小節\|取ってくる" | sed "s/^/$i /"; rm -rf cache/$i.rekodo.wav'
cd $H; python3 tesuto/oto_kurabe.py --gyou $F $D
