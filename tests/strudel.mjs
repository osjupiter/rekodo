// 本物のStrudelをブラウザなしで鳴らす部品: narasu(譜面の文字, {cycles, from, tail, dake}) → [左, 右]
import 'node-web-audio-api/polyfill.js'
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { spawnSync } from 'node:child_process'
// ブラウザの代わり
for (const k of ['addEventListener', 'removeEventListener', 'postMessage', 'dispatchEvent']) window[k] ??= () => {}
globalThis.document ??= { addEventListener() {}, removeEventListener() {}, dispatchEvent() {} }
globalThis.CustomEvent ??= class extends Event { constructor(t, i) { super(t); this.detail = i?.detail } }

// ネットの読みこみは一度取ったら手元(torihon/)に置く。毎回取りに行くと、途中で止まることがある
{ const dir = new URL('./torihon/', import.meta.url).pathname, moto = globalThis.fetch; mkdirSync(dir, { recursive: true })
  globalThis.fetch = async (u, o) => { u = String(u?.url ?? u).replaceAll(" ", "%20"); if (!u.startsWith('http')) return moto(u, o); const f = dir + createHash('sha1').update(u).digest('hex')
    if (!existsSync(f)) { const t = `${f}.${process.pid}`, r = spawnSync('curl', ['-sfL', '--retry', '3', '--max-time', '60', '-o', t, '--', u]); if (r.status) return new Response('', { status: 404 }); renameSync(t, f) }
    return new Response(readFileSync(f)) } }

const core = await import('@strudel/core')
const sd = await import('superdough')
const web = { ...sd, ...await import('@strudel/webaudio') }
const mini = await import('@strudel/mini')
const { registerSoundfonts, setSoundfontUrl } = await import('@strudel/soundfonts')
const { transpiler } = await import('@strudel/transpiler')
// strudel.cc の版にはあるが npm の版にはまだない
core.Pattern.prototype.FX ??= function (...t) { return t.reduce((p, f) => p.withValue(e => n => ({ ...e, FX: (e.FX ?? []).concat(n) })).appLeft(core.reify(f)), this) }

let cps = 0.5, total
const arrange = (...s) => { total = s.reduce((a, [n]) => a + Number(n), 0); return core.arrange(...s) }
const setcps = x => { cps = Number(x) }
await core.evalScope(core, web, mini, import('@strudel/tonal'), {
  setcps, setCps: setcps, setcpm: x => setcps(x / 60), setCpm: x => setcps(x / 60), arrange,
  slider: v => core.pure(v), sliderWithID: (_, v) => core.pure(v), hush() {},
})
Object.assign(globalThis, { setcps, setcpm: x => setcps(x / 60), arrange })

const rate = 48000
OfflineAudioContext.prototype.close ??= async () => {}
// この部品は録音を48kHzに直すのが荒い(高い音が減る)。ブラウザはきれいに直すので、ffmpegで直しておく
OfflineAudioContext.prototype.decodeAudioData = async function (b, ok) { const r = spawnSync('ffmpeg', ['-v', 'error', '-i', '-', '-ar', String(this.sampleRate), '-f', 'wav', '-c:a', 'pcm_f32le', '-'], { input: Buffer.from(b), maxBuffer: 1 << 30 }).stdout, ch = r.readUInt16LE(22), i = r.indexOf('data') + 8, n = Math.floor((r.length - i) / 4 / ch), u = this.createBuffer(ch, Math.max(n, 1), this.sampleRate); for (let c = 0; c < ch; c++) { const d = new Float32Array(n); for (let k = 0; k < n; k++) d[k] = r.readFloatLE(i + 4 * (k * ch + c)); u.copyToChannel(d, c) } ok?.(u); return u }
const boot = new OfflineAudioContext(2, 1, rate)
web.setAudioContext(boot)
web.registerSynthSounds(); web.registerZZFXSounds()
// gm_ の音色。Strudelと同じデータを配布元のGitHubから読む
setSoundfontUrl('https://raw.githubusercontent.com/felixroos/webaudiofontdata/master/sound'); registerSoundfonts()
// ドラムマシンの音。Strudelのサイトが最初から読み込んでいるのと同じもの
await web.samples('https://raw.githubusercontent.com/felixroos/dough-samples/main/tidal-drum-machines.json')


// 書いた譜面に出てくる名前だけ見ればいいので、ほかの録音は名前の一覧だけ読む (音は鳴らすときに取る)
for (const u of ['tidalcycles/uzu-drumkit/main/strudel', 'felixroos/dough-samples/main/piano', 'felixroos/dough-samples/main/vcsl', 'tidalcycles/uzu-wavetables/main/strudel', 'felixroos/dough-samples/main/mridangam']) await web.samples(`https://raw.githubusercontent.com/${u}.json`)
{ const d = await (await fetch('https://raw.githubusercontent.com/felixroos/dough-samples/main/Dirt-Samples.json')).json(); await web.samples(Object.fromEntries(['casio', 'crow', 'insect', 'wind', 'jazz', 'metal', 'east', 'space', 'numbers', 'num'].filter(k => d[k]).map(k => [k, d[k]])), d._base) }
await web.aliasBank('https://raw.githubusercontent.com/todepond/samples/main/tidal-drum-machines-alias.json')
const kara = { cps: .5 }
export const narasu = async (code, { cycles: nagasa, from = 0, tail = 4, dake, iu = () => {} } = {}) => {
cps = kara.cps; total = undefined; web.setAudioContext(boot); web.resetGlobalEffects?.()
const t0 = performance.now()
const { pattern } = await core.evaluate(code, transpiler)
const cycles = +(nagasa ?? total ?? 16), body = cycles / cps, secs = body + tail
iu(`${cycles}小節 ${body.toFixed(2)}秒  準備 ${((performance.now() - t0) / 1000).toFixed(1)}秒`)

const ctx = new OfflineAudioContext(2, Math.ceil(secs * rate), rate)
web.setAudioContext(ctx)
web.setSuperdoughAudioController(null)   // 新しいctxで作り直させる
await web.initAudio({ maxPolyphony: 1024 })
// キックなどで引っこむ計算(duck)は本来その瞬間に時計で動く。書き出しは時計どおりに進まないので、同じ形を先に予約しておく
{ const c = web.getSuperdoughAudioController(), now = new WeakMap()
  const atai = (e, t) => t >= e.t2 ? 1 : t >= e.t1 ? e.d * (1 / e.d) ** ((t - e.t1) / (e.t2 - e.t1)) : t >= e.t0 ? e.c * (e.d / e.c) ** ((t - e.t0) / (e.t1 - e.t0)) : e.c
  Object.getPrototypeOf(c.getOrbit('~')).duck = function (t, onset = 0, attack = .1, depth = 1) {
    attack = Math.max(attack, .002); const g = this.output.gain, t0 = Math.max(t - .01, 0), mae = now.get(this), cur = mae ? atai(mae, t0) : 1
    g.cancelScheduledValues(t0); mae && t0 < mae.t2 ? g.exponentialRampToValueAtTime(cur, t0) : g.setValueAtTime(cur, t0)
    const d = Math.min(Math.max(1 - Math.sqrt(depth), .01), cur), e = { t0, t1: t + onset, t2: t + onset + attack, c: cur, d }
    g.exponentialRampToValueAtTime(d, Math.max(e.t1, t0 + 1e-6)); g.exponentialRampToValueAtTime(1, e.t2); now.set(this, e) }
  if (from) for (const h of pattern.queryArc(0, from, { _cps: cps })) c.getOrbit(h.value.orbit ?? 1, [0, 1]) }

const haps = pattern.queryArc(from, from + cycles, { _cps: cps }).filter(h => h.hasOnset())
  .sort((a, b) => a.whole.begin - b.whole.begin)
clearInterval(globalThis.hoshiMihari)   // 書き出しは実時間で進まないので、止まったと見なす監視を切る
let bad = 0
const play = async h => {
  h.ensureObjectValue()
  const t = (h.whole.begin.valueOf() - from) / cps, v = h.value
  if (dake && !dake.toLowerCase().split(',').includes(((v.bank ? v.bank + '_' : '') + v.s).toLowerCase())) { if (v.duckorbit != null) { const c = web.getSuperdoughAudioController(); c.getOrbit(v.orbit ?? 1, [0, 1]); c.duck(v.duckorbit, t, v.duckonset, v.duckattack, v.duckdepth) } return }
  try { await web.superdough(h.value, t, h.duration.valueOf() / cps, cps, h.whole.begin.valueOf()) }
  catch (e) { if (!bad++) iu('鳴らせない音: ' + h.value.s + ' ' + e) }
}
// 1秒ずつ先に並べながら進める(全部いっぺんに並べると重い)
let i = 0
const fill = async until => { while (i < haps.length && (haps[i].whole.begin.valueOf() - from) / cps < until) await play(haps[i++]) }
await fill(2)
const stops = []
for (let s = 1; s < body; s++) stops.push(ctx.suspend(s).then(async () => { await fill(s + 2); await ctx.resume() }))
// bmod は音の頭で時計が鳴ってからつながる。書き出しでは時計を待ってくれないので、そこで少し止める
for (const t of new Set(haps.filter(h => h.value.bmod || h.value.FX?.some(f => f.bmod)).map(h => Math.ceil(((h.whole.begin.valueOf() - from) / cps * rate) / 128 + 1) * 128 / rate))) if (t % 1 && t < body) stops.push(ctx.suspend(t).then(async () => { await new Promise(r => setTimeout(r, 20)); await ctx.resume() }))
const t1 = performance.now()
await new Promise(r => setTimeout(r, 200))   // 止める予約が全部入る前に走り出すと途中で落ちる
const buf = await ctx.startRendering()
await Promise.all(stops)
iu(`音 ${haps.length}個  失敗 ${bad}  書き出し ${((performance.now() - t1) / 1000).toFixed(1)}秒`)

return [buf.getChannelData(0), buf.getChannelData(1)] }
// 24bitのWAVに
export const wav = (dst, ch, n = ch[0].length) => {
let peak = 0
for (const c of ch) for (let k = 0; k < n; k++) peak = Math.max(peak, Math.abs(c[k]))
const v = Buffer.alloc(44 + n * 6)   // 24bit
v.write('RIFF'); v.writeUInt32LE(36 + n * 6, 4); v.write('WAVEfmt ', 8); v.writeUInt32LE(16, 16); v.writeUInt16LE(1, 20); v.writeUInt16LE(2, 22)
v.writeUInt32LE(rate, 24); v.writeUInt32LE(rate * 6, 28); v.writeUInt16LE(6, 32); v.writeUInt16LE(24, 34); v.write('data', 36); v.writeUInt32LE(n * 6, 40)
for (let k = 0, p = 44; k < n; k++) for (const c of ch) { v.writeIntLE(Math.round(Math.max(-1, Math.min(1, c[k])) * 8388607), p, 3); p += 3 }
writeFileSync(dst, v); return 20 * Math.log10(peak) }
