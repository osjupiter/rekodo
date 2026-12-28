// Times the WAV export of strudel.cc with the same songs as bench.html, by pressing its own Export button.
// strudel.cc has to be allowed to load it, so in the rekodo folder:  npx http-server -p 8000 --cors
// Then paste this into strudel.cc and press update:  import('http://localhost:8000/tests/bench/bench_strudel.js')
import { longScore } from './bench_scores.js'
const here = new URL('.', import.meta.url), sleep = ms => new Promise(ok => setTimeout(ok, ms)), median = l => l.toSorted((a, b) => a - b)[l.length >> 1], sec = ms => `${(ms / 1000).toFixed(2)} s`
document.getElementById('rekodo-bench')?.remove()
const box = document.createElement('div'), out = document.createElement('pre'), frame = document.createElement('iframe'), say = text => { out.textContent += text + '\n' }
box.id = 'rekodo-bench'; box.style = 'position:fixed;inset:0;z-index:99999;background:#fff;color:#000;overflow:auto;padding:8px'; out.style.whiteSpace = 'pre-wrap'; frame.style = 'width:100%;height:420px;border:0'; document.body.append(box)
let w, log
const button = text => [...w.document.querySelectorAll('button')].find(b => b.textContent.trim() === text)
/** A fresh strudel.cc in the frame. The site hides its panels in a frame, so it is told that it is the top page */
async function fresh() {
  await new Promise(ok => { frame.onload = ok; frame.src = 'about:blank' }); w = frame.contentWindow
  const html = await (await fetch('/')).text(); w.document.open(); w.document.write(html.replace(/<head[^>]*>/, '$&<script>window.parent = window</script>')); w.document.close()
  while (!w.document.querySelector('.cm-content')) await sleep(50)
  for (let k = 0; k < 400 && !w.getSound?.('rolandtr808_bd'); k++) await sleep(50) // the list of drum machines
  await sleep(1500); log = {}; w.document.addEventListener('strudel.log', e => { const m = String(e.detail.message).replace(/[\d.]+/g, '#').slice(0, 80); log[m] = (log[m] ?? 0) + 1 })
  if (!button('Export to WAV')) button('export').click(); while (!button('Export to WAV')) await sleep(50)
  const click = w.HTMLAnchorElement.prototype.click; w.HTMLAnchorElement.prototype.click = function () { if (!this.download) click.call(this) } // do not fill the downloads folder
  w.document.dispatchEvent(new w.MouseEvent('mousedown', { bubbles: true })); await sleep(2000) // the audio starts on the first click
}
function setScore(text) { const c = w.document.querySelector('.cm-content'), v = c.cmView?.view ?? c.cmTile?.view ?? c.cmView?.rootView?.view; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: text } }) }
function setNumber(i, x) { const n = w.document.querySelectorAll('input[type=number]')[i]; Object.getOwnPropertyDescriptor(w.HTMLInputElement.prototype, 'value').set.call(n, String(x)); for (const e of ['input', 'change']) n.dispatchEvent(new w.Event(e, { bubbles: true })) }
/** Presses Export and waits for the finished WAV */
const wav = () => new Promise((ok, fail) => {
  const make = w.URL.createObjectURL, start = performance.now(), t = setTimeout(() => fail(Error('no file after 15 minutes')), 9e5)
  w.URL.createObjectURL = b => { if (b.type === 'audio/wav') { clearTimeout(t); w.URL.createObjectURL = make; ok([performance.now() - start, b]) } return make.call(w.URL, b) }; button('Export to WAV').click()
})
/** Length, channels and the level of each bar in dB, to see that nothing is missing */
async function look(blob, bars) {
  const v = new DataView(await blob.arrayBuffer()), ch = v.getUint16(22, true), n = Math.floor((v.byteLength - 44) / 2 / ch), levels = []
  for (let k = 0; k < bars; k++) { const a = Math.floor(n * k / bars), z = Math.floor(n * (k + 1) / bars); let e = 0; for (let i = a; i < z; i++) e += (v.getInt16(44 + i * 2 * ch, true) / 32768) ** 2; levels.push((10 * Math.log10(e / (z - a) + 1e-12)).toFixed(1)) }
  return `${(n / v.getUint32(24, true)).toFixed(2)} s, ${ch} channels, level of each bar: ${levels.join(' ')}`
}
async function run(name, score, edit, bars, runs, polyphony = 1024) {
  const first = [], again = []
  try {
    for (let k = 0; k < runs; k++) {
      await fresh(); setScore(score); setNumber(1, bars); setNumber(3, polyphony); await sleep(300); const [a, x] = await wav(); first.push(a); await sleep(500)
      setScore(edit(score, k)); await sleep(300); const [b, y] = await wav(); again.push(b); say(`${name}: ${sec(a)}, after one edit ${sec(b)}`)
      if (!k) say(`  ${await look(x, bars)}\n  ${await look(y, bars)}\n  ${JSON.stringify(Object.fromEntries(Object.entries(log).filter(([m]) => !/preloading|rendering|load sound|ready|loaded|updated/.test(m))))}`)
    }
    say(`== ${name}, medians of ${runs}: first ${sec(median(first))}, after one edit ${sec(median(again))}`)
  } catch (e) { say(`${name} stopped: ${e.message} ${JSON.stringify(log)}`) }
}
const get = async f => (await fetch(new URL('../../playground/' + f, here))).text(), set = (name, value) => (s, k) => { const o = s.replace(new RegExp(`(const ${name}\\s*= slider\\()[^,]+`), `$1${value(k)}`); if (o === s) throw Error('nothing to edit'); return o }
// The recording is loaded from an address, because megabytes of pasted text would slow down the editor
const long = async n => { const s = longScore(n), uri = s.match(/data:[^']+/)[0]; return s.replace(uri, URL.createObjectURL(await (await fetch(uri)).blob())) }
const tests = {
  'small.js': async () => run('small.js', await get('small.js'), (s, k) => s.replace('lpf(500)', `lpf(4${k}0)`), 8, 5),
  'Long recordings': async () => { for (const n of [30, 60]) await run(`${n} s recording`, await long(n), set('cutoff', k => 1100 + 500 * k), n / 2, 5) },
  'Uzu Funk': async () => run('Uzu Funk', await get('uzu.js'), set('shamiVol', k => .41 + k * .01), 44, 3),
  'Uzu Funk, polyphony 128': async () => run('Uzu Funk, polyphony 128', await get('uzu.js'), set('shamiVol', k => .41 + k * .01), 44, 1, 128),
}
for (const name in tests) { const b = document.createElement('button'); b.textContent = name; b.style = 'font:inherit;color:#000;border:1px solid #000;padding:4px 12px;margin:0 8px 8px 0'; b.onclick = async () => { for (const x of box.querySelectorAll('button')) x.disabled = true; for (const x of document.querySelectorAll('button')) if (x.textContent.trim() === 'stop') x.click(); await tests[name](); say('Done'); for (const x of box.querySelectorAll('button')) x.disabled = false }; box.append(b) }
box.append(frame, out)
