// 小さい譜面ごとに、本物のStrudelの答えと rekodo の答えを1音ずつ比べる:  node tesuto.mjs [rekodoのフォルダ] [行番号…]
import 'node-web-audio-api/polyfill.js'
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
for (const k of ['addEventListener','removeEventListener','postMessage','dispatchEvent']) window[k] ??= () => {}
globalThis.document ??= { addEventListener() {}, removeEventListener() {}, dispatchEvent() {} }
const [ie = '../rekodo', ...dake] = process.argv.slice(2), T = '/tmp/kotae/'; mkdirSync(T, { recursive: true })
const core = await import('@strudel/core'), web = { ...await import('superdough'), ...await import('@strudel/webaudio') }, mini = await import('@strudel/mini'), { transpiler } = await import('@strudel/transpiler')
const CPS = .5, mae = console.log; console.log = console.warn = console.error = () => {}
await core.evalScope(core, web, mini, import('@strudel/tonal'), import('@strudel/draw'), { slider: v => core.pure(v), sliderWithID: (_, v) => core.pure(v) })
const r = core.repl({ getTime: () => 0, transpiler, onSchedule() {}, onEvalError: e => { erra = e }, setInterval: () => 0, clearInterval() {} }); let erra
// 値を、比べやすい形にそろえる。r は数の丸め
const ataeru = x => x === undefined || x === null || typeof x == 'number' && !isFinite(x) ? null : typeof x == 'boolean' ? +x : Array.isArray(x) ? x.map(ataeru) : typeof x == 'object' ? (x.valueOf && typeof x.valueOf() == 'number' ? x.valueOf() : Object.fromEntries(Object.entries(x).filter(([k]) => k != '__ids').sort(([a], [b]) => a < b ? -1 : 1).map(([k, v]) => [k, ataeru(v)]))) : x
const onaji = (a, b) => typeof a == 'number' && typeof b == 'number' ? Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(a)) : a && b && typeof a == 'object' && typeof b == 'object' ? Object.keys(a).length == Object.keys(b).length && Object.keys(a).every(k => onaji(a[k], b[k])) : a === b
const narabu = l => l.map(x => [x, x[0].toFixed(5) + JSON.stringify(x.slice(1), (k, v) => typeof v == 'number' ? +v.toPrecision(5) : v)]).sort((a, b) => a[1] < b[1] ? -1 : 1).map(x => x[0])
const hon = async g => { erra = null; core.setDefaultJoin('in'); core.useRNG('legacy'); const p = await r.evaluate(g, false); if (erra) throw erra; if (!p) throw Error('パターンがない')
  const o = []; for (let c = 0; c < 6; c++) for (const h of p.query(new core.State(new core.TimeSpan(core.Fraction(c), core.Fraction(c + 1)), { _cps: CPS })).filter(h => h.hasOnset())) { h.ensureObjectValue(); const { duration, bank, s = 'triangle', ...v } = h.value; if (Math.abs(v.gain ?? 1) < 1e-4 && !v.duckorbit) continue; if (typeof v.note == 'string') v.note = core.noteToMidi(v.note)
    o.push([h.whole.begin.valueOf(), h.duration.valueOf(), Object.fromEntries(Object.entries({ ...ataeru(v), s: ((bank ? bank + '_' : '') + s).toLowerCase() }).filter(x => x[1] !== null))]) } return o }
const gyou = readFileSync(ie + '/tesuto/kaku.txt', 'utf8').trim().split('\n'); let ok = 0, ng = 0
for (const [i, g] of gyou.entries()) { if (dake.length && !dake.includes(String(i + 1))) continue; let a, b, e1, e2
  try { a = await hon(g) } catch (e) { e1 = 'ほんもの: ' + e.message }
  try { writeFileSync(T + i + '.js', g + '\n'); execFileSync(process.env.REKODO ?? ie + '/target/release/rekodo', [T + i + '.js', '--ichiran', T + i + '.ji', '--nagasa', '6'], { stdio: ['ignore', 'ignore', 'pipe'] }); b = readFileSync(T + i + '.ji', 'utf8').split('\n').filter(Boolean).map(l => { const [t, d, v] = l.split('\t'); return [+t, +d, ataeru(JSON.parse(v))] }) } catch (e) { e2 = 'rekodo: ' + (e.stderr?.toString().trim() || e.message) }
  if (!e1 && !e2) { a = narabu(a); b = narabu(b); const j = a.findIndex((x, j) => !onaji(x, b[j])); if (a.length == b.length && j < 0) { if (a.length) { ok++; continue } e1 = '音が1つもない' } else e2 = `${a.length}音と${b.length}音  ${JSON.stringify(a[Math.max(j, 0)])?.slice(0, 260)}  ≠  ${JSON.stringify(b[Math.max(j, 0)])?.slice(0, 260)}` }
  if (e1 && e2 && !/panicked/.test(e2)) { ok++; continue }   // どちらも同じ所で止まる
  ng++; mae(`${i + 1}行 NG  ${g.slice(0, 150)}\n   ${[e1, e2].filter(Boolean).join('\n   ')}`) }
mae(`${gyou.length}行のうち ${ok}行ぴったり, ${ng}行ちがう`); process.exit(ng ? 1 : 0)
