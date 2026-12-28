// Compares the notes of the real Strudel and rekodo one by one, for every small score:  node check_notes.mjs [REKODO_FOLDER] [line numbers…]
import 'node-web-audio-api/polyfill.js'
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
for (const k of ['addEventListener','removeEventListener','postMessage','dispatchEvent']) window[k] ??= () => {}
globalThis.document ??= { addEventListener() {}, removeEventListener() {}, dispatchEvent() {} }
const [home = '../rekodo', ...only] = process.argv.slice(2), T = '/tmp/notes/'; mkdirSync(T, { recursive: true })
const core = await import('@strudel/core'), web = { ...await import('superdough'), ...await import('@strudel/webaudio') }, mini = await import('@strudel/mini'), { transpiler } = await import('@strudel/transpiler')
const CPS = .5, print = console.log; console.log = console.warn = console.error = () => {}
await core.evalScope(core, web, mini, import('@strudel/tonal'), import('@strudel/draw'), { slider: v => core.pure(v), sliderWithID: (_, v) => core.pure(v) })
const r = core.repl({ getTime: () => 0, transpiler, onSchedule() {}, onEvalError: e => { failure = e }, setInterval: () => 0, clearInterval() {} }); let failure
// Brings values into a form that is easy to compare
const normalize = x => x === undefined || x === null || typeof x == 'number' && !isFinite(x) ? null : typeof x == 'boolean' ? +x : Array.isArray(x) ? x.map(normalize) : typeof x == 'object' ? (x.valueOf && typeof x.valueOf() == 'number' ? x.valueOf() : Object.fromEntries(Object.entries(x).filter(([k]) => k != '__ids').sort(([a], [b]) => a < b ? -1 : 1).map(([k, v]) => [k, normalize(v)]))) : x
const same = (a, b) => typeof a == 'number' && typeof b == 'number' ? Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(a)) : a && b && typeof a == 'object' && typeof b == 'object' ? Object.keys(a).length == Object.keys(b).length && Object.keys(a).every(k => same(a[k], b[k])) : a === b
const sorted = l => l.map(x => [x, x[0].toFixed(5) + JSON.stringify(x.slice(1), (k, v) => typeof v == 'number' ? +v.toPrecision(5) : v)]).sort((a, b) => a[1] < b[1] ? -1 : 1).map(x => x[0])
const strudel = async g => { failure = null; core.setDefaultJoin('in'); core.useRNG('legacy'); const p = await r.evaluate(g, false); if (failure) throw failure; if (!p) throw Error('no pattern')
  const o = []; for (let c = 0; c < 6; c++) for (const h of p.query(new core.State(new core.TimeSpan(core.Fraction(c), core.Fraction(c + 1)), { _cps: CPS })).filter(h => h.hasOnset())) { h.ensureObjectValue(); const { duration, bank, s = 'triangle', ...v } = h.value; if (Math.abs(v.gain ?? 1) < 1e-4 && !v.duckorbit) continue; if (typeof v.note == 'string') v.note = core.noteToMidi(v.note)
    o.push([h.whole.begin.valueOf(), h.duration.valueOf(), Object.fromEntries(Object.entries({ ...normalize(v), s: ((bank ? bank + '_' : '') + s).toLowerCase() }).filter(x => x[1] !== null))]) } return o }
const lines = readFileSync(home + '/tests/patterns.txt', 'utf8').trim().split('\n'); let ok = 0, bad = 0
for (const [i, g] of lines.entries()) { if (only.length && !only.includes(String(i + 1))) continue; let a, b, e1, e2
  try { a = await strudel(g) } catch (e) { e1 = 'Strudel: ' + e.message }
  try { writeFileSync(T + i + '.js', g + '\n'); execFileSync(process.env.REKODO ?? home + '/target/release/rekodo', [T + i + '.js', '--notes', T + i + '.notes', '--bars', '6'], { stdio: ['ignore', 'ignore', 'pipe'] }); b = readFileSync(T + i + '.notes', 'utf8').split('\n').filter(Boolean).map(l => { const [t, d, v] = l.split('\t'); return [+t, +d, normalize(JSON.parse(v))] }) } catch (e) { e2 = 'rekodo: ' + (e.stderr?.toString().trim() || e.message) }
  if (!e1 && !e2) { a = sorted(a); b = sorted(b); const j = a.findIndex((x, j) => !same(x, b[j])); if (a.length == b.length && j < 0) { if (a.length) { ok++; continue } e1 = 'no notes at all' } else e2 = `${a.length} notes and ${b.length} notes  ${JSON.stringify(a[Math.max(j, 0)])?.slice(0, 260)}  !=  ${JSON.stringify(b[Math.max(j, 0)])?.slice(0, 260)}` }
  if (e1 && e2 && !/panicked/.test(e2)) { ok++; continue }   // both stop at the same place
  bad++; print(`line ${i + 1} FAIL  ${g.slice(0, 150)}\n   ${[e1, e2].filter(Boolean).join('\n   ')}`) }
print(`${ok} of ${lines.length} lines match exactly, ${bad} differ`); process.exit(bad ? 1 : 0)
