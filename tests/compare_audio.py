# Compares two WAV files: level, tone (per third of an octave), overlap of the waveforms, and how the level moves (every 1/20 s)
#   python3 compare_audio.py strudel.wav rekodo.wav [seconds to skip in rekodo's] [name]
import sys,numpy as np
def read(path):
    b=open(path,'rb').read();i=b.index(b'data')+8;d=np.frombuffer(b[i:len(b)-(len(b)-i)%3],np.uint8).reshape(-1,3).astype(np.int32)
    x=(d[:,0]|d[:,1]<<8|d[:,2]<<16);x=np.where(x>=1<<23,x-(1<<24),x)/8388608;return x[:len(x)//2*2].reshape(-1,2)
def rms(x): return float(np.sqrt(np.mean(x**2))+1e-9)
db=lambda x:20*np.log10(x)
def bands(x):
    n=8192;w=np.hanning(n);f=np.fft.rfftfreq(n,1/48000);p=np.zeros(len(f))
    for c in range(2):
        for i in range(0,len(x)-n,n//2): p+=np.abs(np.fft.rfft(x[i:i+n,c]*w))**2
    e=[31.25*2**(k/3) for k in range(29)];return np.array([p[(f>=a)&(f<b)].sum()+1e-12 for a,b in zip(e,e[1:])])
def compare(a,b):
    n=min(len(a),len(b));a,b=a[:n],b[:n];overlap=float((a*b).sum()/np.sqrt((a**2).sum()*(b**2).sum()+1e-18))
    p,q=bands(a),bands(b);d=10*np.log10(q/q.sum())-10*np.log10(p/p.sum());ok=p>p.max()*1e-4;tone=float(np.sqrt((d[ok]**2*p[ok]**.5).sum()/(p[ok]**.5).sum()));k=int(np.argmax(np.abs(np.where(ok,d,0))))
    m=2400;g=lambda x:np.array([rms(x[i:i+m]) for i in range(0,n-m,m)]);u,v=g(a),g(b);t=u>u.max()*.05;motion=float(np.sqrt(np.mean((db(v[t])-db(u[t]))**2)))
    return dict(level=db(rms(b))-db(rms(a)),tone=tone,worst=(round(31.25*2**((k+.5)/3)),float(d[k])),overlap=overlap,motion=motion,lr=(db(rms(b[:,0]))-db(rms(a[:,0])),db(rms(b[:,1]))-db(rms(a[:,1]))))
def show(name,k): print(f"{name:30} level {k['level']:+6.2f} dB (left {k['lr'][0]:+.2f}, right {k['lr'][1]:+.2f})  tone off by {k['tone']:5.2f} dB (most at {k['worst'][0]} Hz, {k['worst'][1]:+.1f} dB)  motion off by {k['motion']:5.2f} dB  overlap {k['overlap']:.4f}")
def passes(name,k):                               # random sounds have a different waveform every time, so judge those by level and tone
    return abs(k['level'])<1 and k['tone']<1.5 if '(random)' in name else abs(k['level'])<.1 and k['overlap']>.99
if __name__=='__main__' and sys.argv[1]=='--lines':
    lines=open(sys.argv[2]).read().strip().split('\n');bad=[]
    for i in sys.argv[3:]:
        name=lines[int(i)-1].split(' | ')[0]
        try: k=compare(read(f'/tmp/audio/{i}.strudel.wav'),read(f'/tmp/audio/{i}.rekodo.wav'));ok=passes(name,k);print(f'{i:>3}','  ok ' if ok else ' FAIL',end=' ');show(name,k)
        except Exception as e: ok=False;print(f'{i:>3}  FAIL {name} cannot be compared: {e}')
        if not ok: bad.append(i)
    print(f'{len(sys.argv)-3-len(bad)} of {len(sys.argv)-3} lines pass'+(f', failed: {" ".join(bad)}' if bad else ''))
elif __name__=='__main__':
    a,b=read(sys.argv[1]),read(sys.argv[2]);s=float(sys.argv[3]) if len(sys.argv)>3 else 0;b=b[round(s*48000):];show(sys.argv[4] if len(sys.argv)>4 else '',compare(a,b))
