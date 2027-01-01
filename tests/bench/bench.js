// Drives the playground in a frame, the way a person would, and measures it
import { longScore, manyScore, wavUri } from './bench_scores.js'
const $ = id => document.getElementById(id), frame = $('page'), sleep = ms => new Promise(ok => setTimeout(ok, ms))
const median = l => l.toSorted((a, b) => a - b)[l.length >> 1], sec = ms => `${(ms / 1000).toFixed(2)} s`, ms = x => `${x.toFixed(1)} ms`
const row = (...cells) => { const r = $('out').insertRow(); for (const c of cells) r.insertCell().textContent = c }
const now = text => { $('now').textContent = text }
let w, d
async function fresh() {
  frame.src = '../../playground/?fresh&' + Math.random(); await new Promise(ok => { frame.onload = ok }); w = frame.contentWindow; d = w.document
  while (!d.getElementById('score')?.value) await sleep(20); w.focus(); d.getElementById('score').focus()
}
const area = () => d.getElementById('score'), message = () => d.getElementById('message').textContent
/** Runs an action and waits for a message. Returns the time to each pattern that shows up, ending with the last */
async function until(act, ...patterns) {
  const times = [], start = performance.now(), old = message()
  return new Promise((ok, fail) => {
    const look = () => { const t = message(); if (d.getElementById('message').classList.contains('error')) { o.disconnect(); return fail(Error(t)) } patterns.forEach((p, i) => { if (times[i] === undefined && p.test(t)) times[i] = performance.now() - start }); if (times[patterns.length - 1] !== undefined) { o.disconnect(); ok(Object.assign(times, { text: t })) } }
    const o = new w.MutationObserver(look); d.getElementById('message').textContent = ''; o.observe(d.getElementById('message'), { childList: true, characterData: true, subtree: true, attributes: true }); act()
  })
}
const HEARD = /^(Started|Updated|Rendered|This part)/, DONE = /^Rendered|whole song took/
const press = id => d.getElementById(id).click()
const slide = (name, value) => { const n = d.querySelector(`#controls input[aria-label="${name}"]`) ?? [...d.querySelectorAll('#controls label')].find(x => x.firstChild.textContent === name).querySelector('input'); n.value = value; n.dispatchEvent(new w.Event('input')) }
const paste = text => { const t = new w.DataTransfer(); t.setData('text/plain', text); const e = new w.ClipboardEvent('paste', { clipboardData: t, bubbles: true, cancelable: true }); if (area().dispatchEvent(e)) d.execCommand('insertText', false, text) }
const take = type => { const t = new w.DataTransfer(); const e = new w.ClipboardEvent(type, { clipboardData: t, bubbles: true, cancelable: true }), native = area().dispatchEvent(e); return native ? area().value.slice(area().selectionStart, area().selectionEnd) : t.getData('text/plain') }
const key = (key, shiftKey = false) => area().dispatchEvent(new w.KeyboardEvent('keydown', { key, shiftKey, ctrlKey: true, bubbles: true, cancelable: true }))
const setScore = text => { area().focus(); area().select(); paste(text) }
const frameTime = async act => { const t = performance.now(); act(); const call = performance.now() - t; await new Promise(ok => w.requestAnimationFrame(() => w.setTimeout(ok))); return [call, performance.now() - t] }

const runs = {
  async song() {
    const open = [], full = [], edit = [], whole = [], save = []
    for (let k = 0; k < 6; k++) {
      now(`Uzu Funk, run ${k} of 5`); await fresh(); const [a, b] = await until(() => press('play'), HEARD, DONE)
      if (!k) { row('Uzu Funk, first visit (downloads the drum samples)', `sound after ${sec(a)}`, `all of it after ${sec(b)}`); continue }
      open.push(a); full.push(b); await sleep(500)
      const [e, f] = await until(() => slide('shamisen', .3 + k * .05), HEARD, DONE); edit.push(e); whole.push(f); await sleep(300)
      const [s] = await until(() => d.querySelector('[data-format=wav]').click(), /^Saved/); save.push(s)
    }
    now('Uzu Funk, with the page open for 5 s first'); await fresh(); await sleep(5000); const [r] = await until(() => press('play'), HEARD, DONE)
    row('Uzu Funk, medians of 5', `Play to first sound ${sec(median(open))}`, `Play to all rendered ${sec(median(full))}`)
    row('', `Shamisen volume: heard ${sec(median(edit))}`, `all updated ${sec(median(whole))}`); row('', `Save the WAV ${sec(median(save))}`, `with the page open for 5 s first: sound after ${sec(r)}`)
  },
  // From pressing Export to the finished WAV, without playing: a fresh page first, then again after one edit
  async export() {
    const small = await (await fetch('../../playground/small.js')).text(), songs = [
      ['small.js', small, k => setScore(small.replace('lpf(500)', `lpf(4${k}0)`))], ['Uzu Funk', null, k => slide('shamisen', .41 + k * .01)],
      ...[30, 60].map(n => [`${n} s recording`, longScore(n), k => slide('cutoff', 1100 + 500 * k)])]
    for (const [name, score, edit] of songs) {
      const first = [], again = []; for (let k = 0; k < 5; k++) {
        now(`${name}, export ${k + 1} of 5`); await fresh(); if (score) setScore(score); await sleep(300); const wav = () => until(() => d.querySelector('[data-format=wav]').click(), /^Saved/)
        first.push((await wav())[0]); await sleep(500); edit(k); await sleep(300); again.push((await wav())[0])
      }
      row(`${name}, export to WAV`, `first ${sec(median(first))}`, `after one edit ${sec(median(again))}`)
    }
  },
  async long() {
    for (const seconds of [30, 60]) {
      now(`Preparing ${seconds} seconds`); await sleep(50); const score = longScore(seconds); await fresh(); setScore(score)
      const [a, b] = await until(() => press('play'), HEARD, DONE); row(`${seconds} s recording, ${(score.length / 1e6).toFixed(1)} MB of text`, `first sound ${sec(a)}`, `all rendered ${sec(b)}`)
      for (const [name, base, step] of [['cutoff', 1000, 500], ['reverb', .35, .05], ['drive', 1.5, .3]]) {
        const heard = [], all = []; for (let k = 0; k < 5; k++) { now(`${seconds} s, ${name} ${k + 1} of 5`); await sleep(400); const [x, y] = await until(() => slide(name, base + step * k), HEARD, DONE); heard.push(x); all.push(y) }
        row(`${seconds} s, ${name}`, `heard ${sec(median(heard))}`, `all updated ${sec(median(all))}`)
      }
    }
  },
  async sliders() {
    now('Playing'); await fresh(); const start = performance.now(), n0 = w.renderCount(); const [a, b] = await until(() => press('play'), HEARD, DONE); row('Uzu Funk from the start', `${w.renderCount() - n0} steps`, `heard ${sec(a)}, all ${sec(b)}`)
    const bar = d.getElementById('busy'); let shares = []; new w.MutationObserver(() => { const v = bar.getAttribute('aria-valuenow'); if (v !== null && bar.classList.contains('on')) shares.push(+v) }).observe(bar, { attributes: true })
    for (const name of ['drums', 'bass', 'koto', 'shamisen', 'shakuhachi', 'taiko and bells', 'master']) {
      const heard = [], all = [], steps = []; let steady = true, top = 0
      for (let k = 0; k < 3; k++) { now(`${name}, ${k + 1} of 3`); await sleep(900); shares = []; const n = w.renderCount(), [x, y] = await until(() => slide(name, .4 + k * .03), HEARD, DONE); heard.push(x); all.push(y); steps.push(w.renderCount() - n); steady &&= shares.every((s, i) => !i || s >= shares[i - 1]); top = Math.max(top, ...shares) }
      row(name, `steps ${steps.join(', ')}`, `heard ${sec(median(heard))}, all ${sec(median(all))}, highest number shown before the end ${top}%${steady ? '' : ', WENT BACKWARDS'}`)
    }
    now('Dragging'); await sleep(900); let n = w.renderCount(); const [y] = await until(async () => { for (let k = 0; k < 25; k++) { slide('koto', .5 + k * .01); await sleep(40) } }, DONE); await sleep(1500); row('koto dragged for 1 s', `${w.renderCount() - n} steps`, `all ${sec(y)}`)
    n = w.renderCount(); slide('koto', .5); slide('koto', .74); await sleep(1500); row('A slider that ends where it was', `${w.renderCount() - n} steps`, '')
  },
  async memory() {
    const show = async (name, more = '') => { await sleep(300); const use = await w.memoryUse(), mb = x => `${(x / 1e6).toFixed(0)} MB`, total = Object.values(use).reduce((a, x) => a + x, 0); row(name, `kept ${mb(total)}${more}`, Object.entries(use).filter(x => x[1] > 5e5).map(x => `${x[0]} ${mb(x[1])}`).join(', ')) }
    const pick = async name => { const l = d.getElementById('song'); l.value = [...l.options].find(x => x.text === name).value; l.dispatchEvent(new w.Event('change')); await sleep(500) }
    now('Opening'); await fresh(); await sleep(500); await show('Page opened'); now('Playing'); await until(() => press('play'), DONE); await show('Uzu Funk played')
    const times = []; for (let k = 0; k < 30; k++) { now(`Slider move ${k + 1} of 30`); await sleep(200); times.push((await until(() => slide(['shamisen', 'koto', 'bass'][k % 3], .3 + k * .01), DONE))[0]) } await show('30 slider moves', `, median ${sec(median(times))}`)
    for (let k = 0; k < 6; k++) { now(`Changing songs, ${k + 1} of 6`); await pick(k % 2 ? 'Uzu Funk' : 'Small example'); await until(() => press('play'), DONE) } await show('Songs changed 6 times')
    now('A 10 MB score'); setScore(manyScore(20, 10)); await until(() => press('play'), DONE); await show('10 MB score played')
    for (let k = 0; k < 10; k++) { now(`Replacing recordings, ${k + 1} of 10`); area().focus(); const a = area().value.indexOf('⟦'), z = area().value.indexOf('⟧') + 1; area().setSelectionRange(a, z); paste(wavUri(44100, 1, (i, t) => Math.sin(t * (1000 + 200 * k)) * Math.exp(-t * 4))); await until(() => press('play'), DONE) } await show('10 recordings replaced')
  },
  async editor() {
    const check = (name, ok, more = '') => row(name, ok ? 'pass' : 'FAIL', more)
    now('Editor checks'); await fresh(); const uri = wavUri(8000, 1, (i, t) => Math.sin(t * 3000) * .5), uri2 = wavUri(8000, .8, (i, t) => Math.sin(t * 5000) * .5)
    const score = `const bars = 2\nsamples({ a: '${uri}', b: '${uri2}' })\ns("a b a b")\n`
    setScore(score); check('Pasted bytes become tags', area().value.length < 200, area().value.split('\n')[1])
    area().select(); check('Copy gives the full score', take('copy') === score)
    const short = area().value, at = short.indexOf('⟦'), end = short.indexOf('⟧') + 1
    area().setSelectionRange(end, end); const back = new w.InputEvent('beforeinput', { inputType: 'deleteContentBackward', bubbles: true, cancelable: true }); area().dispatchEvent(back)
    check('Backspace removes a whole tag', area().value === short.slice(0, at) + short.slice(end)); key('z'); check('Undo brings it back', area().value === short)
    area().setSelectionRange(at, end); const cut = take('cut'); check('Cut takes the full bytes', cut === uri && !area().value.includes('#1')); paste(cut); check('Paste puts them back', area().value === short)
    const states = []; for (const c of ['z', 'z', 'z', 'Z', 'Z', 'Z']) { key(c, c === 'Z'); states.push(area().value.slice(0, 60)) }
    check('Undo and redo', area().value === short, area().value === short ? '' : JSON.stringify(states)); setScore(score); check('Pasting over everything', area().value === short, JSON.stringify(area().value))
    area().setSelectionRange(end + 3, end + 3); await sleep(50); area().setSelectionRange(at + 3, at + 3); await sleep(50); check('The caret stays out of tags', area().selectionStart <= at || area().selectionStart >= end, String(area().selectionStart - at))
    let r = await until(() => press('play'), DONE); check('Plays', true, r.text)
    const p = d.getElementById('paint').parentNode, box = p.getBoundingClientRect(), line = parseFloat(w.getComputedStyle(area()).lineHeight), text = p.textContent; check('The coloured text matches', text === short + '\n' && Math.abs(p.scrollWidth - area().scrollWidth) <= 20, `heights ${box.height}, ${area().scrollHeight}, widths ${p.scrollWidth}, ${area().scrollWidth}, ${text === short + '\n' ? '' : JSON.stringify(text)}`)
    setScore(Array.from({ length: 200 }, (_, k) => `// ${k} ${'x'.repeat(200)}`).join('\n')); area().scrollTop = 1000; area().scrollLeft = 300; await sleep(100); const q = d.getElementById('paint').parentNode.getBoundingClientRect(), e = area().getBoundingClientRect(); check('The coloured text scrolls along', Math.abs(q.top - e.top + 1000) < 1 && Math.abs(q.left - e.left + 300) < 1, `${q.top - e.top}, ${q.left - e.left}`)
    setScore(`samples({ broken: 'data:audio/wav;base64,${'Q'.repeat(800)}' })\ns("broken")\n`); r = await until(() => press('play'), DONE).then(x => x.text, e => 'error: ' + e.message); check('A damaged recording is named', /error: .*broken/.test(r), r)
    await fresh(); const tone = await (await fetch(uri)).arrayBuffer(), dropped = new w.DataTransfer(); dropped.items.add(new w.File([tone], 'My tone.wav', { type: 'audio/wav' })); d.getElementById('song').value = [...d.getElementById('song').options].at(-1).value; d.getElementById('song').dispatchEvent(new w.Event('change')); await sleep(200)
    area().dispatchEvent(new w.DragEvent('drop', { dataTransfer: dropped, bubbles: true, cancelable: true })); await sleep(400); const added = area().value; check('A dropped file becomes a tag', added.includes('⟦wav'), added.split('\n').find(x => x.includes('⟦')) ?? message())
    area().select(); const full = take('copy'); check('The dropped file is complete', full.includes(uri.split(',')[1])); r = await until(() => press('play'), DONE).then(x => x.text, e => 'error: ' + e.message); check('A score with a dropped file plays', !r.startsWith('error'), r)
    const blobs = [], make = w.URL.createObjectURL; w.URL.createObjectURL = b => { blobs.push(b); return make.call(w.URL, b) }
    for (const b of d.querySelectorAll('[data-format]:not([data-format=link])')) { const [t] = await until(() => b.click(), /^Saved/), blob = blobs.at(-1), head = b.dataset.format === 'wav' ? await blob.slice(0, 4).text() === 'RIFF' : (await blob.text()).includes(uri.split(',')[1]); check(`Export ${b.dataset.format}`, head, message()) }
    for (const mb of [1, 5, 10]) {
      await fresh(); const big = manyScore(20, mb); now(`${mb} MB`); await sleep(50); area().select()
      const [call, shown] = await frameTime(() => paste(big)), keys = [], scroll = []; area().setSelectionRange(area().value.length, area().value.length); d.execCommand('insertText', false, '// ')
      for (let k = 0; k < 40; k++) keys.push(await frameTime(() => d.execCommand('insertText', false, 'x'))); for (let k = 0; k < 40; k++) scroll.push(await frameTime(() => { area().scrollTop = k * 10 }))
      area().select(); const t = performance.now(), same = take('copy').startsWith(big.trimEnd()), copy = performance.now() - t; const [x, y] = await until(() => press('play'), HEARD, DONE)
      row(`${(big.length / 1e6).toFixed(1)} MB, 20 recordings`, `paste ${ms(call)} (on screen ${ms(shown)}), key press ${ms(median(keys.map(x => x[0])))} (slowest ${ms(Math.max(...keys.map(x => x[0])))}), scroll ${ms(median(scroll.map(x => x[0])))}, copy ${ms(copy)} ${same ? '' : 'FAIL'}`, `first sound ${sec(x)}, all ${sec(y)}`)
      const other = wavUri(44100, 1, (i, t) => Math.sin(t * 2000) * Math.exp(-t * 4)); area().focus(); const a = area().value.indexOf('⟦'), z = area().value.indexOf('⟧') + 1; area().setSelectionRange(a, z); paste(other); r = await until(() => press('play'), DONE); row(`${mb} MB, one recording replaced`, r.text, sec(r[0]))
    }
  },
}
for (const b of document.querySelectorAll('[data-run]')) b.onclick = async () => { for (const x of document.querySelectorAll('button')) x.disabled = true; try { await runs[b.dataset.run](); now(`Done. ${navigator.hardwareConcurrency} logical cores, ${navigator.userAgent}`) } catch (e) { now(`Stopped: ${e.message}`) } for (const x of document.querySelectorAll('button')) x.disabled = false }
