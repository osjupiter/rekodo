# 音の素材を自分で取ってくる。サウンドフォント(gm_…)とドラムマシンはStrudelと同じ配布元から。48kHzのf32にして index.txt に並べる
#   rekodo の中に入っていて、足りない音があると自動で動く。いまいるフォルダの sozai/ に置く
import fcntl,re,base64,subprocess,urllib.request as u,urllib.parse as up,os,json,sys
os.makedirs("sozai",exist_ok=True);os.chdir("sozai");kagi=open("../cache/tori.kagi","w");fcntl.flock(kagi,fcntl.LOCK_EX)   # 同時に2つ動いたら、順番に
FONT="https://raw.githubusercontent.com/felixroos/webaudiofontdata/master/sound/"
DRUM="https://raw.githubusercontent.com/felixroos/dough-samples/main/tidal-drum-machines.json"
GM="../cache/gm.mjs"
get=lambda x:u.urlopen(x).read()
def dec(b,out):
    open("../cache/tori.in","wb").write(b);ch=int(subprocess.run("ffprobe -v error -show_entries stream=channels -of csv=p=0 ../cache/tori.in",shell=True,capture_output=True,text=True).stdout.strip().split("\n")[0].strip(","));ch=min(ch,2)
    subprocess.run(["ffmpeg","-y","-v","error","-i","../cache/tori.in","-ar","48000","-ac",str(ch),"-f","f32le",out],check=True);return ch
idx={}                                            # 名前 -> 行  (名前 種類 低 高 基準 ループ頭秒 ループ尻秒 ch ファイル)
if os.path.exists("index.txt"):
    for l in open("index.txt"): idx.setdefault(l.split()[0],[]).append(l.strip())
def font(n):                                      # gm_piano:3 は、並んでいる音色の3つ目
    na,_,ban=n.partition(":");gm=open(GM).read();f=re.search(na+r"\s*:\s*\[(.*?)\]",gm,re.S).group(1);f=re.findall(r"^\s*'([^']+)'",re.sub(r"//.*","",f),re.M);f=f[int(float(ban or 0))%len(f)];p=n.replace(":","_");t=get(FONT+f+".js").decode();o=[]
    for i,z in enumerate(t.split("zones")[1].split("{")[1:]):
        g=lambda k:float(re.search(k+r"\s*:\s*(-?[\d.]+)",z).group(1));m=re.search(r"\bfile\s*:\s*'([^']+)'",z)
        if not m: raise SystemExit(f"{n}: 知らない形式のゾーン")
        sr,a,b=g("sampleRate"),g("loopStart"),g("loopEnd");lp=1<a<b;ch=dec(base64.b64decode(m.group(1)),f"{p}_{i}.f32")
        o.append(f"{n} font {int(g('keyRangeLow'))} {int(g('keyRangeHigh'))} {(g('originalPitch')-100*g('coarseTune')-g('fineTune'))/100} {a/sr if lp else 0} {b/sr if lp else 0} {ch} {p}_{i}.f32")
    return o
def sample(n,b,base=36): ch=dec(b,n+(f"_{base}" if base!=36 else "")+".f32");return f"{n} sample 0 127 {base} 0 0 {ch} {n}"+(f"_{base}" if base!=36 else "")+".f32"
dm=None
for n in sys.argv[1:]:
    if n.lower() in {k.lower() for k in idx}: continue
    if n.startswith("gm_"): idx[n]=font(n)
    elif os.path.exists(n): k=os.path.splitext(os.path.basename(n))[0];nm,_,b=k.partition("@");idx.setdefault(nm,[]).append(sample(nm,open(n,"rb").read(),int(b or 36)))
    else:
        dm=dm or {k.lower():v for k,v in json.loads(get(DRUM)).items()};f=dm.get(n.lower());f=f and (f if isinstance(f,str) else f[0])
        if not f: continue
        idx[n]=[sample(n,get(dm["_base"]+up.quote(f)))]
    print(n,len(idx.get(n,[])) or "")
open("index.txt","w").write("\n".join(l for v in idx.values() for l in v)+"\n")
