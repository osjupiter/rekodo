# Downloads sounds and lists them in index.txt, as 48 kHz 32-bit float files.
# Soundfonts (gm_...) and drum machines come from the same places Strudel uses.
# rekodo runs this by itself when a sound is missing:  python3 fetch_sounds.py FOLDER NAME...
import base64, fcntl, json, os, re, subprocess, sys
import urllib.parse as up, urllib.request as u

os.makedirs(sys.argv[1], exist_ok=True)
os.chdir(sys.argv[1])
lock = open("../cache/fetch.lock", "w")
fcntl.flock(lock, fcntl.LOCK_EX)  # one at a time
FONT = "https://raw.githubusercontent.com/felixroos/webaudiofontdata/master/sound/"
DRUM = "https://raw.githubusercontent.com/felixroos/dough-samples/main/tidal-drum-machines.json"
GM = "../cache/gm.mjs"
get = lambda x: u.urlopen(x).read()


def decode(data, out):
    open("../cache/fetch.in", "wb").write(data)
    probe = "ffprobe -v error -show_entries stream=channels -of csv=p=0 ../cache/fetch.in"
    ch = int(subprocess.run(probe, shell=True, capture_output=True, text=True).stdout.strip().split("\n")[0].strip(","))
    ch = min(ch, 2)
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", "../cache/fetch.in", "-ar", "48000", "-ac", str(ch), "-f", "f32le", out], check=True)
    return ch


# name -> lines of "name kind low high base loop_start loop_end channels file" (loop points in seconds)
index = {}
if os.path.exists("index.txt"):
    for l in filter(str.strip, open("index.txt")):
        index.setdefault(l.split()[0], []).append(l.strip())


def font(n):
    # gm_piano:3 is the third variation in the list
    name, _, number = n.partition(":")
    files = re.search(name + r"\s*:\s*\[(.*?)\]", open(GM).read(), re.S).group(1)
    files = re.findall(r"^\s*'([^']+)'", re.sub(r"//.*", "", files), re.M)
    f = files[int(float(number or 0)) % len(files)]
    prefix, text, lines = n.replace(":", "_"), get(FONT + f + ".js").decode(), []
    for i, zone in enumerate(text.split("zones")[1].split("{")[1:]):
        g = lambda k: float(re.search(k + r"\s*:\s*(-?[\d.]+)", zone).group(1))
        m = re.search(r"\bfile\s*:\s*'([^']+)'", zone)
        if not m:
            raise SystemExit(f"{n}: unknown zone format")
        sr, a, b = g("sampleRate"), g("loopStart"), g("loopEnd")
        loops = 1 < a < b
        out = f"{prefix}_{i}.f32"
        ch = decode(base64.b64decode(m.group(1)), out)
        base = (g("originalPitch") - 100 * g("coarseTune") - g("fineTune")) / 100
        lines.append(f"{n} font {int(g('keyRangeLow'))} {int(g('keyRangeHigh'))} {base} {a / sr if loops else 0} {b / sr if loops else 0} {ch} {out}")
    return lines


def sample(n, data, base=36):
    out = n + (f"_{base}" if base != 36 else "") + ".f32"
    return f"{n} sample 0 127 {base} 0 0 {decode(data, out)} {out}"


drums = None
for n in sys.argv[2:]:
    if n.lower() in {k.lower() for k in index}:
        continue
    if n.startswith("gm_"):
        index[n] = font(n)
    elif os.path.exists(n):
        # a local file: NAME@MIDI_NOTE.ext
        name, _, base = os.path.splitext(os.path.basename(n))[0].partition("@")
        index.setdefault(name, []).append(sample(name, open(n, "rb").read(), int(base or 36)))
    else:
        drums = drums or {k.lower(): v for k, v in json.loads(get(DRUM)).items()}
        f = drums.get(n.lower())
        f = f and (f if isinstance(f, str) else f[0])
        if not f:
            continue
        index[n] = [sample(n, get(drums["_base"] + up.quote(f)))]
    print(n, len(index.get(n, [])) or "")
open("index.txt", "w").write("".join(l + "\n" for v in index.values() for l in v))
