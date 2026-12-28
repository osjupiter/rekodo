// 裏で動く係。rekodo.wasm を動かして、できた音と音符の一覧を返す
import { Hako } from './hako.js'
let hako, mattari = new Map(), ban = 0
const hajime = WebAssembly.compileStreaming(fetch('./rekodo.wasm')).catch(async () => WebAssembly.compile(await (await fetch('./rekodo.wasm')).arrayBuffer())).then(m => hako = new Hako(m))
// 音のファイルをほどくのは表(ページ)にしかできないので、頼んで待つ
const sagasu = (iru, yomu) => new Promise((ok, ng) => { const k = ++ban; mattari.set(k, { ok, ng }); postMessage({ k, iru: iru.map(x => x[0] === 'oto' && !/^https?:/.test(x[2]) ? [...x, yomu(x[2])] : x) }) })
onmessage = async ({ data: d }) => {
  if (d.k) { const m = mattari.get(d.k); mattari.delete(d.k); return d.ng ? m.ng(new Error(d.ng)) : m.ok(d.mono) }
  try {
    await hajime; hako.oku('kyoku.js', d.fu); for (const [p, b] of d.file ?? []) hako.oku(p, b)
    const r = await hako.ugokasu(['kyoku.js', 'out.wav', ...d.args], sagasu)
    if (r.code) return postMessage({ id: d.id, ng: r.err })
    const wav = hako.yomu('out.wav').slice()
    postMessage({ id: d.id, wav, onpu: hako.moji('cache/onpu'), err: r.err }, [wav.buffer])
  } catch (e) { postMessage({ id: d.id, ng: e.message ?? String(e) }) }
}
