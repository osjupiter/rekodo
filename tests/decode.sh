# Do the audio file readers give the same samples as ffmpeg, and do they survive damaged files?  bash decode.sh REKODO_FOLDER   (needs ffmpeg)
cd $1; T=$(mktemp -d); F="ffmpeg -v error -y"
# chords that change, noise and clicks, different on both sides
S="aevalsrc=exprs=.3*sin(2*PI*220*t*(1+floor(t*2)/4))+.15*sin(2*PI*3300*t)+.2*(random(0)-.5)*exp(-9*mod(t\,.5))|.3*sin(2*PI*330*t)+.2*(random(1)-.5)*exp(-20*mod(t\,.25)):s=44100:d=3"
$F -f lavfi -i "$S" -c:a pcm_f32le $T/src.wav
m() { o=$1; shift; $F -i $T/src.wav "$@" $T/$o & }
m wav_u8.wav -c:a pcm_u8; m wav_s16.wav -c:a pcm_s16le; m wav_s24_48k.wav -c:a pcm_s24le -ar 48000; m wav_s32.wav -c:a pcm_s32le; m wav_f64_96k.wav -c:a pcm_f64le -ar 96000; m wav_alaw.wav -c:a pcm_alaw; m wav_mulaw_22k.wav -c:a pcm_mulaw -ar 22050; m wav_odd_rate.wav -ar 26040; m wav_odder_rate.wav -ar 44099; m wav_8k_mono.wav -ar 8000 -ac 1
m flac_16.flac -sample_fmt s16; m flac_24_96k.flac -sample_fmt s32 -ar 96000; m flac_mono_best.flac -ac 1 -compression_level 12; m flac_fast.flac -sample_fmt s16 -compression_level 0
m mp3_128.mp3 -b:a 128k; m mp3_320_48k.mp3 -b:a 320k -ar 48000; m mp3_vbr.mp3 -q:a 4; m mp3_mono_32k.mp3 -b:a 64k -ac 1 -ar 32000; m mp3_mpeg2_22k.mp3 -b:a 64k -ar 22050; m mp3_mpeg25_11k.mp3 -b:a 24k -ar 11025; m mp3_mpeg25_8k.mp3 -b:a 16k -ar 8000 -ac 1; m mp3_no_tag.mp3 -b:a 192k -write_xing 0; m mp3_left_right.mp3 -b:a 192k -joint_stereo 0; m mp3_shine.mp3 -c:a libshine -b:a 128k; m mp3_id3.mp3 -b:a 128k -metadata title="A title" -id3v2_version 3
m ogg_q0.ogg -c:a libvorbis -q:a 0; m ogg_q5.ogg -c:a libvorbis -q:a 5; m ogg_q10_48k.ogg -c:a libvorbis -q:a 10 -ar 48000; m ogg_mono_22k.ogg -c:a libvorbis -ac 1 -ar 22050; m ogg_8k.ogg -c:a libvorbis -ar 8000
m surround_6.wav -af "pan=5.1|FL=c0|FR=c1|FC=.5*c0|LFE=c1|BL=.3*c1|BR=.2*c0" -c:a pcm_s16le; m surround_6.flac -af "pan=5.1|FL=c0|FR=c1|FC=.5*c0|LFE=c1|BL=.3*c1|BR=.2*c0" -sample_fmt s16; m surround_6.ogg -af "pan=5.1|FL=c0|FR=c1|FC=.5*c0|LFE=c1|BL=.3*c1|BR=.2*c0" -c:a libvorbis -q:a 6; m surround_4.wav -af "pan=quad|FL=c0|FR=c1|BL=.3*c1|BR=.2*c0" -c:a pcm_s16le
wait
for f in $T/*.*; do $F -i $f -af "aresample=48000,aformat=sample_fmts=flt:channel_layouts=mono|stereo" -c:a pcm_f32le -f wav $f.f32 & done; wait
REKODO_AUDIO=$T REKODO_ROUNDS=$2 cargo test --profile ${PROFILE:-test} decode -- --nocapture --test-threads 2 2>&1 | grep -E "dB|pass|FAIL|panick|error|src/"; rm -rf "$T"
