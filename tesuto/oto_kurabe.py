# 2つのWAVを比べる: 音量の差、音色(1/3オクターブごと)の差、波形の重なり具合、音の大きさの動き(1/20秒ごと)の差
#   python3 oto_kurabe.py ほんもの.wav rekodo.wav [rekodoの頭の秒] [名前]
import sys,numpy as np
def yomu(p):
    b=open(p,'rb').read();i=b.index(b'data')+8;d=np.frombuffer(b[i:len(b)-(len(b)-i)%3],np.uint8).reshape(-1,3).astype(np.int32)
    x=(d[:,0]|d[:,1]<<8|d[:,2]<<16);x=np.where(x>=1<<23,x-(1<<24),x)/8388608;return x[:len(x)//2*2].reshape(-1,2)
def rms(x): return float(np.sqrt(np.mean(x**2))+1e-9)
db=lambda x:20*np.log10(x)
def obi(x):
    n=8192;w=np.hanning(n);f=np.fft.rfftfreq(n,1/48000);p=np.zeros(len(f))
    for c in range(2):
        for i in range(0,len(x)-n,n//2): p+=np.abs(np.fft.rfft(x[i:i+n,c]*w))**2
    e=[31.25*2**(k/3) for k in range(29)];return np.array([p[(f>=a)&(f<b)].sum()+1e-12 for a,b in zip(e,e[1:])])
def kurabe(a,b):
    n=min(len(a),len(b));a,b=a[:n],b[:n];r=float((a*b).sum()/np.sqrt((a**2).sum()*(b**2).sum()+1e-18))
    p,q=obi(a),obi(b);d=10*np.log10(q/q.sum())-10*np.log10(p/p.sum());ok=p>p.max()*1e-4;iro=float(np.sqrt((d[ok]**2*p[ok]**.5).sum()/(p[ok]**.5).sum()));k=int(np.argmax(np.abs(np.where(ok,d,0))))
    m=2400;g=lambda x:np.array([rms(x[i:i+m]) for i in range(0,n-m,m)]);u,v=g(a),g(b);t=u>u.max()*.05;ugoki=float(np.sqrt(np.mean((db(v[t])-db(u[t]))**2)))
    return dict(oto=db(rms(b))-db(rms(a)),iro=iro,ichiban=(round(31.25*2**((k+.5)/3)),float(d[k])),kasanari=r,ugoki=ugoki,lr=(db(rms(b[:,0]))-db(rms(a[:,0])),db(rms(b[:,1]))-db(rms(a[:,1]))))
def hyouji(na,k): print(f"{na:14} 音量{k['oto']:+6.2f}dB (左{k['lr'][0]:+.2f} 右{k['lr'][1]:+.2f})  音色のずれ{k['iro']:5.2f}dB (いちばん大きいのは{k['ichiban'][0]}Hzで{k['ichiban'][1]:+.1f}dB)  動きのずれ{k['ugoki']:5.2f}dB  波形の重なり{k['kasanari']:.4f}")
def ii(na,k):                                     # 合格か。乱数を使う音は波形が毎回ちがうので、大きさと音色で見る
    return abs(k['oto'])<1 and k['iro']<1.5 if '(乱)' in na else abs(k['oto'])<.1 and k['kasanari']>.99
if __name__=='__main__' and sys.argv[1]=='--gyou':
    g=open(sys.argv[2]).read().strip().split('\n');ng=[]
    for i in sys.argv[3:]:
        na=g[int(i)-1].split(' | ')[0]
        try: k=kurabe(yomu(f'/tmp/oto/{i}.hon.wav'),yomu(f'/tmp/oto/{i}.rekodo.wav'));ok=ii(na,k);print(f'{i:>3}','○' if ok else '×',end=' ');hyouji(na,k)
        except Exception as e: ok=False;print(f'{i:>3} × {na} くらべられない: {e}')
        if not ok: ng.append(i)
    print(f'{len(sys.argv)-3}行のうち {len(sys.argv)-3-len(ng)}行が合格'+(f'  だめ: {" ".join(ng)}' if ng else ''))
elif __name__=='__main__':
    a,b=yomu(sys.argv[1]),yomu(sys.argv[2]);s=float(sys.argv[3]) if len(sys.argv)>3 else 0;b=b[round(s*48000):];hyouji(sys.argv[4] if len(sys.argv)>4 else '',kurabe(a,b))
