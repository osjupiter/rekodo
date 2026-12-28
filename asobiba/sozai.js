// 音の素材を取ってきて、rekodo が読める波形にほどく
const HZ = 48000
let temoto                                   // このページと一緒に置いてある素材 { URL: 中身のbase64 }
const toru = async (u, han) => {
  temoto ??= await fetch('./temoto.json').then(r => r.ok ? r.json() : {}).catch(() => ({}))
  if (!han && temoto[u]) return Uint8Array.from(atob(temoto[u]), c => c.charCodeAt())
  const q = u.replaceAll('#', '%23').replaceAll(' ', '%20')
  let r; try { r = await fetch(q, han ? { headers: { Range: han } } : {}) } catch { throw new Error(`音の素材を取ってこれなかった: ${u.split('/').slice(-2).join('/')}`) }
  if (!r.ok) throw new Error(`音の素材がない: ${u.split('/').slice(-2).join('/')}`)
  return new Uint8Array(await r.arrayBuffer())
}
// WAV に書いてある速さ。波形の表は速さを変えずに読む
const hayasa = b => { const s = String.fromCharCode(...b.subarray(0, 4)), v = new DataView(b.buffer, b.byteOffset); if (s !== 'RIFF') return HZ; for (let i = 12; i + 16 < b.length; i += 8 + v.getUint32(i + 4, true) + (v.getUint32(i + 4, true) & 1)) if (v.getUint32(i, false) === 0x666d7420) return v.getUint32(i + 12, true); return HZ }
const hodoku = async (b, hz) => new OfflineAudioContext(2, 1, hz || hayasa(b)).decodeAudioData(b.slice().buffer)
const bytes = f => new Uint8Array(f.buffer, f.byteOffset, f.byteLength)
async function oto(b, hz) {
  const a = await hodoku(b, hz), n = Math.min(a.numberOfChannels, 2), o = new Uint8Array(4 + n * a.length * 4); o[0] = n
  for (let c = 0; c < n; c++) o.set(bytes(a.getChannelData(c)), 4 + c * a.length * 4)
  return o
}
// サウンドフォント。gm_piano:3 は、並んでいる音色の3つ目
const moku = []
async function font(na) {
  const [n, ban] = na.split(':'), l = (await import('./gm.mjs')).default[n]
  if (!l) throw new Error(`${na} という楽器はない`)
  const t = new TextDecoder().decode(await toru(`https://raw.githubusercontent.com/felixroos/webaudiofontdata/master/sound/${l[Math.trunc(ban || 0) % l.length]}.js`))
  const z = t.split('zones')[1].split('{').slice(1), p = na.replace(':', '_')
  return Promise.all(z.map(async (z, i) => {
    const g = k => +z.match(new RegExp(k + '\\s*:\\s*(-?[\\d.]+)'))[1], m = z.match(/\bfile\s*:\s*'([^']+)'/)
    const a = await hodoku(Uint8Array.from(atob(m[1]), c => c.charCodeAt()), HZ), ch = Math.min(a.numberOfChannels, 2), o = new Float32Array(a.length * ch)
    for (let c = 0; c < ch; c++) { const d = a.getChannelData(c); for (let j = 0; j < d.length; j++) o[j * ch + c] = d[j] }
    const s = g('sampleRate'), [x, y] = [g('loopStart'), g('loopEnd')], lp = x > 1 && x < y, f = `${p}_${i}.f32`
    moku.push([na, 'font', g('keyRangeLow'), g('keyRangeHigh'), (g('originalPitch') - 100 * g('coarseTune') - g('fineTune')) / 100, lp ? x / s : 0, lp ? y / s : 0, ch, f].join(' '))
    return ['sozai/' + f, bytes(o)]
  }))
}
const totta = new Set()
/** rekodo がほしがったものを全部そろえて、[置く所, 中身] の一覧にする */
export async function sorou(iru, susumi) {
  let n = 0; const o = [], kazu = iru.length, sumi = () => susumi(++n, kazu)
  const hitotsu = async ([shu, a, b, c, d]) => {
    if (shu === 'ito') o.push([a, await toru(b, c)])
    if (shu === 'oto') o.push([a, await oto(d ?? await toru(b), +c)])
    if (shu === 'gm') { if (totta.has(a)) throw new Error(`${a} が読めない`); o.push(...await font(a)); totta.add(a) }
    sumi()
  }
  const machi = iru.filter(x => x[0]); await Promise.all(Array.from({ length: 8 }, async () => { for (let x; x = machi.shift();) await hitotsu(x) }))
  if (iru.some(x => x[0] === 'gm')) o.push(['sozai/index.txt', new TextEncoder().encode(moku.join('\n') + '\n')])
  return o
}
