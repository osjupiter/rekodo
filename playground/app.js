import { createEditor, fileSize } from './editor.js'
import { loadSounds } from './sounds.js'
import { createRoll } from './notes.js'
import { connectAI } from './connect.js'
import { toLink, hasLink, fromLink } from './share.js'

const $ = id => document.getElementById(id), TURN = Math.PI * 2, wrap = (x, n) => (x % n + n) % n
// ?theme=dark or ?theme=light overrides the system setting
{ const t = new URLSearchParams(location.search).get('theme'); if (t === 'dark' || t === 'light') { document.documentElement.dataset.theme = t; document.querySelector('h1 source').media = t === 'dark' ? 'all' : 'not all' } }
const still = matchMedia('(prefers-reduced-motion: reduce)')
const say = (text, error = false) => { $('message').textContent = text; $('message').classList.toggle('error', error) }
const count = (n, word) => `${n.toLocaleString('en')} ${word}${n === 1 ? '' : 's'}`

// ----- Saved scores -----
// ?fresh starts from the original examples and saves nothing
const db = new Promise(ok => { if (new URLSearchParams(location.search).has('fresh')) return ok(null); try { const r = indexedDB.open('rekodo', 1); r.onupgradeneeded = () => r.result.createObjectStore('scores'); r.onsuccess = () => ok(r.result); r.onerror = () => ok(null) } catch { ok(null) } })
const saved = async (mode, f) => { const d = await db; return d && new Promise(ok => { try { const r = f(d.transaction('scores', mode).objectStore('scores')); r.onsuccess = () => ok(r.result); r.onerror = () => ok(null) } catch { ok(null) } }) }
const recall = key => saved('readonly', s => s.get(key)), remember = (key, value) => saved('readwrite', s => s.put(value, key))

// ----- The render worker -----
const worker = new Worker('./worker.js', { type: 'module' }), jobs = new Map(); let jobCount = 0, watched = 0, hasRenderer = false
worker.onerror = e => say(`This browser could not run rekodo: ${e.message ?? 'unknown error'}`, true)
worker.onmessage = async ({ data: d }) => {
  if (d.ready) { hasRenderer = true; return stage('Reading the score') }
  if (d.progress) return d.id === watched && showProgress(d.progress)
  if (d.ask) {
    try { const files = await loadSounds(d.wanted, (n, all, name) => { if (d.id === watched) stage(`Loading sounds, ${n} of ${all}`, name) }); if (d.id === watched) stage('Preparing the notes'); worker.postMessage({ ask: d.ask, files }) } catch (e) { worker.postMessage({ ask: d.ask, error: e.message }) }
    return
  }
  jobs.get(d.id)(d); jobs.delete(d.id)
}
const ask = (message, id = ++jobCount) => new Promise(ok => { jobs.set(id, ok); worker.postMessage({ id, ...message }) })
// The progress of this one is shown
const askAndWatch = message => { watched = jobCount + 1; return ask(message) }

// ----- "Rendering 43%" -----
// While something is going on, a light runs around the record, and the line under it says what. When sound is already playing,
// it appears only if that takes longer than a moment, so quick edits do not flicker
let share = null, busyTimer, busyText = '', busyDetail = '', busySince = 0, stageSince = 0
const isBusy = () => $('busy').classList.contains('on')
function busy(text, part = null, detail = '') {
  if (text !== busyText) stageSince = performance.now()
  busyText = text; busyDetail = detail; share = part; const e = $('busy')
  if (part === null) e.removeAttribute('aria-valuenow'); else e.setAttribute('aria-valuenow', Math.round(part * 100))
  if (isBusy()) showBusy(); else if (!playing) startBusy(); else busyTimer ??= setTimeout(startBusy, 350)
}
function startBusy() { clearTimeout(busyTimer); busyTimer = null; busySince = performance.now(); $('busy').classList.add('on'); showBusy() }
function showBusy() {
  const s = Math.floor((performance.now() - stageSince) / 1000), e = $('busy'), full = busyText + (busyDetail && ` (${busyDetail})`) + (s >= 2 ? `, ${s} s` : ''); if (e.textContent !== full) { e.textContent = full; e.setAttribute('aria-valuetext', full) }
  draw()
}
setInterval(() => { if (isBusy() && working) showBusy() }, 500)
function idle() {
  clearTimeout(busyTimer); busyTimer = null; share = null; const e = $('busy')
  setTimeout(() => { if (!busyTimer && !working) { e.classList.remove('on'); draw() } }, Math.max(0, busySince + 500 - performance.now()))
}
// What happens before there are notes to count. The page also prepares the first bars before anyone presses Play, and stays quiet about that
const stage = (text, detail) => { if (working) busy(text, share, detail) }
// A render goes in steps, and each step reports against what was left before it. All of them count toward the same total.
// It says 99% until the whole song is done
let total = 0, peak = 0
function showProgress([done, left, name]) {
  if (name !== undefined) return left ? stage(`Computing sounds, ${done + 1} of ${left}`, name) : stage('Computing the sounds in the score', `${done} so far`)
  if (!working) return
  total ||= left; if (!total) return
  peak = Math.max(peak, Math.min(total, total - left + done))
  busy(`Rendering ${Math.min(99, Math.floor(peak / total * 100))}%`, Math.min(.99, peak / total), `${peak.toLocaleString('en')} of ${count(total, 'note')}`)
}

// ----- Playback -----
let ac, playing, notes = [], soundNames = [], length = 0, bars = 0, working = false, again = false, complete = false, ready = [0, 0]
let waiting = false, dragged = null, jumped = false, rest = 0, last, whole, clearGlow
// Has the sound at this second been rendered yet?
const isReady = t => complete || wrap(t / length * bars - ready[0], bars) < ready[1]
// If playback catches up with the render, hold it until the next part is done. If an error stopped the render, there is no next part
setInterval(() => { if (!playing || waiting || isReady(placeAt(ac.currentTime + .25))) return; if (!working) return halt(); waiting = true; ac.suspend(); say('Still rendering this part. It plays as soon as it is ready') }, 60)
// Bars that play over and over, as [first, last] counted from 1. null: the whole song does
let region = null
const edges = () => region ? [(region[0] - 1) / bars * length, region[1] / bars * length] : [0, length], isIn = (t, [a, z]) => t >= a && t < z - .005
/** Where the needle is at a time of the audio clock */
const placeAt = t => { const x = t - playing.t0, [a, z] = playing.span; return x < z ? x : a + (x - a) % (z - a) }
const position = () => playing ? placeAt(ac.currentTime) : 0
function silence(fade = .02) {
  if (waiting) { waiting = false; ac.resume() }
  if (!playing) return
  const { source, gain } = playing; rest = position(); gain.gain.setTargetAtTime(0, ac.currentTime, fade / 3); source.stop(playing.buffer.freeAt = ac.currentTime + fade * 2); playing = null; showPlay()
}
const voice = buffer => { const source = ac.createBufferSource(), gain = ac.createGain(), span = edges(); source.buffer = buffer; source.loop = true; [source.loopStart, source.loopEnd] = span; source.connect(gain).connect(ac.destination); return { source, gain, buffer, span } }
function start(buffer, from) {
  silence(); starting = false; const v = voice(buffer), t = ac.currentTime; if (!isIn(from, v.span)) from = v.span[0]
  v.gain.gain.setValueAtTime(0, t); v.gain.gain.linearRampToValueAtTime(1, t + .01); v.source.start(0, from)
  playing = { ...v, t0: t - from }; last = { ...last, buffer }; showPlay()
}
// One button plays and stops. While a song plays, an edit in the score or another song is heard only after it is played again, so Update appears for that
let edited = false
// Sounds that are off, and sounds that play alone. This is for listening: the score stays as it is
const muted = new Set(), alone = new Set(), isOff = s => alone.size ? !alone.has(s) : muted.has(s)
const picks = () => alone.size ? ['--only', [...alone].join()] : muted.size ? ['--mute', [...muted].join()] : []
const allOn = () => { muted.clear(); alone.clear() }
// What was played last, what was heard last, and whether it is another song than the one in the editor
let source = null, heardLast = null, starting = false; const isOther = () => !!playing && source.song !== opened
function showPlay() {
  const b = $('play'), on = !!playing; b.disabled = working && !on
  if (b.classList.contains('on') !== on) { b.classList.toggle('on', on); b.textContent = on ? 'Stop' : 'Play'; b.title = on ? 'Ctrl + .' : 'Ctrl + Enter' }
  $('update').hidden = !(on && edited && editor.text !== (working ? running : last.text))
}
// Swap in a more complete render of the same song, to the sample
function carryOn(buffer) { const t = ac.currentTime + .06, p = placeAt(t), v = voice(buffer); v.source.start(t, p); playing.source.stop(playing.buffer.freeAt = t); playing = { ...v, t0: t - p } }

// A song takes 0.4 MB per second, so buffers are used again as soon as nothing plays them, instead of leaving them to the garbage collector
const pool = []
function toBuffer(channels) {
  const n = channels[0].length, busy = b => b === playing?.buffer || b === last?.buffer && !playing || b.freeAt > ac.currentTime
  for (let i = pool.length; i--;) if (pool[i].length !== n) pool.splice(i, 1)
  let b = pool.find(b => !busy(b)); if (!b) { b = ac.createBuffer(2, n, 48000); if (pool.length < 2) pool.push(b) }
  channels.forEach((x, c) => { b.copyToChannel(x, c); x.buffer.transfer?.(0) }) // transfer(0) gives the memory back right away
  return b
}
// What this page keeps in memory, in bytes, for tests/bench
globalThis.renderCount = () => renders
globalThis.memoryUse = async () => {
  const use = { audio: [...new Set([...pool, last?.buffer, playing?.buffer].filter(Boolean))].reduce((a, b) => a + b.length * 8, 0) }
  for (const [path, , size] of (await ask({ report: true })).files) { const k = path.split('/').slice(0, 2).join('/'); use[k] = (use[k] ?? 0) + size }
  return use
}
// The same 24-bit WAV the renderer made: the song, and what rings after it
function toWav({ buffer: b, tail }) {
  const [l, r] = [0, 1].map(c => { const x = new Float32Array(b.length + tail[c].length); x.set(b.getChannelData(c)); x.set(tail[c], b.length); return x }), n = l.length, o = new Uint8Array(44 + n * 6), v = new DataView(o.buffer), text = (at, s) => { for (let i = 0; i < 4; i++) o[at + i] = s.charCodeAt(i) }
  text(0, 'RIFF'); v.setUint32(4, 36 + n * 6, true); text(8, 'WAVE'); text(12, 'fmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 2, true); v.setUint32(24, 48000, true); v.setUint32(28, 288000, true); v.setUint16(32, 6, true); v.setUint16(34, 24, true); text(36, 'data'); v.setUint32(40, n * 6, true)
  for (let i = 0, k = 44; i < n; i++, k += 6) { const x = l[i] * 8388608, y = r[i] * 8388608; o[k] = x; o[k + 1] = x >> 8; o[k + 2] = x >> 16; o[k + 3] = y; o[k + 4] = y >> 8; o[k + 5] = y >> 16 }
  return o
}
let running = null, runningMix = '', renders = 0, held = false, movedAt = 0, startUp = Infinity
const usual = { time: 0, notes: 0 }; let perSound = .1
/** Learns from the last step how fast this machine is. Returns a guess, in seconds, for a step with this many notes and new sounds: starting up, plus the time for each.
    A step with few notes says little, so it is averaged with a hundred usual ones */
function speed({ log, sounds, waited }) {
  const done = +log.match(/(\d+) rendered/)[1], [, score, samples, total] = log.match(/score ([\d.]+) s, samples ([\d.]+) s, .*total ([\d.]+) s/).map(Number)
  // The score runs its slow functions only the first time
  const work = total - Math.max(0, score + samples - .5); startUp = Math.min(startUp, work); const time = work - startUp * .8
  usual.time += time; usual.notes += done; const k = usual.notes > 300 ? 100 : 0, perNote = done + k < 20 ? .005 : (time + k * usual.time / usual.notes) / (done + k)
  if (sounds) perSound = waited / sounds
  return (notes, sounds) => startUp + sounds * perSound + notes * perNote
}
// While a slider is being dragged, wait for it to rest before starting the long part, which cannot be interrupted
const calm = async () => { while (held && !again && performance.now() - movedAt < 400) await new Promise(ok => setTimeout(ok, 30)) }
// The first bars, rendered when the page opens, so that Play has something to play. A result is used once, and only for the same score
let early = null
const FIRST = ['--range', '0:4']
function prepare() {
  early = null; const { connection, deviceMemory } = navigator; if (connection?.saveData || deviceMemory < 2) return
  const file = loaded, go = () => { if (document.hidden) return document.addEventListener('visibilitychange', go, { once: true }); if (loaded === file && !working && !last && !early) { const score = editor.score; early = { score, id: jobCount + 1, done: ask({ score, args: FIRST }) } } }
  setTimeout(go, 100)
}
async function render(score, args) {
  const e = early; early = null
  if (e?.score === score && String(args) === String(FIRST)) { watched = e.id; const d = await e.done; if (!d.error) return d }
  return askAndWatch({ score, args })
}
/** Has so much of the score changed that it should play from the beginning? Yes, if less than half of the old one is left, counted in lines and .method() calls without their indents and comment marks.
    A small edit can touch every call of a very short score, so half of the text around the edit is enough too */
function isNew(old, text) {
  const parts = x => x.split(/\n|(?=\.[a-z_]\w*\()/i).map(p => p.replace(/^[\s/]+|\s+$/g, '')).filter(Boolean), now = new Set(parts(text)), before = parts(old), most = Math.min(old.length, text.length)
  let a = 0, z = 0; while (a < most && old[a] === text[a]) a++; while (z < most - a && old.at(-1 - z) === text.at(-1 - z)) z++
  return before.filter(p => now.has(p)).length < before.length / 2 && a + z < old.length / 2
}
// How the last render went, for the AI. Those who wait hear of it when the song is done, or 3 seconds after the first part plays. By then the whole score has been read
let outcome = {}, soon = null; const settled = [], hold = () => { clearTimeout(soon); soon = null }, settle = () => { hold(); settled.splice(0).forEach(ok => ok(outcome)) }
/** Renders the score. Plays it while it renders, unless `silent`. What is playing goes on from the same position, unless this is another song.
    `same` goes on with what is playing instead of the score in the editor */
async function play(from = 0, silent = false, same = false) {
  ac ??= new AudioContext({ sampleRate: 48000 }); if (!waiting && !silent) ac.resume()
  if (!same) edited = false; hold(); if (working) { again = same && again !== 'new' ? 'same' : 'new'; return showPlay() }
  if (!same) source = { text: editor.text, score: editor.score, song: opened, file: loaded }
  const job = same && heardLast || source, { text, score, song } = job; if (last && last.song !== song) { setRegion(null); roll.clear(); notes = []; allOn() }
  const only = picks(), mix = String(only)
  working = true; starting = !playing; showPlay(); if (share !== null) busy('Rendering', 0); else busy(hasRenderer ? 'Reading the score' : 'Loading the renderer')
  const began = performance.now(), restart = last && (last.song !== song || isNew(last.text, text)), before = notes, seconds = () => `${((performance.now() - began) / 1000).toFixed(1)} s`
  // Render the bars just ahead of what is playing, swap them in, then do the rest. A small edit is done in one go.
  // Only when the rest would not be ready in time does it go in more steps, because each step costs the same again for starting up
  let first = true, heard, failed = false; const quiet = silent && !playing; running = text; runningMix = mix; total = peak = 0
  for (let size = quiet ? Infinity : 4; ;) {
    if (!first && size >= bars) size = Infinity
    const at = playing && !(first && restart) ? position() : from, bar = length && at ? Math.floor(at / length * bars) - 1 : 0, span = size + (bar ? 1 : 0); jumped = false
    const d = await render(score, [...only, ...size === Infinity ? [] : ['--range', `${bar}:${span}`]]); renders++
    if (song !== opened && (again || !playing)) break // another song was picked, and this one is not heard any more
    if (d.error) { outcome = { error: d.error.replace(/^song\.js: /, '').replace(/^line (\d+)/, (_, n) => `line ${editor.lineOf(+n)}`).replace(/^l/, 'L') }; say(outcome.error, true); failed = true; break }
    const buffer = toBuffer(d.channels), m = d.log.match(/(\d+) bars, (\d+) notes, (\d+) rendered/), old = length, p = position(), more = /\d+ left/.test(d.log), wasComplete = complete && !restart
    bars = +m[1]; length = buffer.duration; complete = !more; ready = [bar, span]; last = { buffer, text, song, mix }; heardLast = job
    if (region?.[1] > bars) setRegion(region[0] > bars ? null : [region[0], bars])
    if (quiet) rest = 0
    else if (first) { start(buffer, (playing ? old && !restart ? p : 0 : old ? from : 0) % length); heard = seconds() }
    else if (playing) carryOn(buffer)
    // Sound first, then the picture
    const later = t => !wasComplete && more && wrap(t - bar, bars) >= span
    notes = d.notes.trim().split('\n').filter(Boolean).map(line => { const [t, n, v] = line.split('\t'), o = JSON.parse(v); return { t: +t, n: +n, sound: o.s, gain: o.gain ?? 1, pitch: o.note, later: later(+t), line } })
    if (before.length) { const left = new Map(); for (const x of before) left.set(x.line, (left.get(x.line) ?? 0) + 1); for (const x of notes) { const k = left.get(x.line) ?? 0; if (k) left.set(x.line, k - 1); else x.glow = true } }
    drawRecord()
    // `again` means that this was still the score before
    if (more && !again) { outcome = { done: `${count(bars, 'bar')} with ${count(+m[2], 'note')}. The first part is ready after ${seconds()}, and the rest is still rendering` }; soon ??= setTimeout(settle, 3000) }
    if (waiting && isReady(placeAt(ac.currentTime + .25))) { waiting = false; ac.resume() }
    if (waiting) say('Still rendering this part. It plays as soon as it is ready')
    else if (more) say(before.length ? `This part was updated in ${heard}. Rendering the rest` : `Started playing after ${heard}. Rendering the rest`)
    else {
      outcome = { done: `Rendered ${count(bars, 'bar')} with ${count(+m[2], 'note')} in ${seconds()}` }
      say(first ? `Rendered ${count(+m[3], 'note')} of ${(+m[2]).toLocaleString('en')} in ${seconds()}` : `${before.length ? 'Updated' : 'Started playing'} after ${heard}. The whole song took ${seconds()}`)
      clearTimeout(clearGlow); clearGlow = setTimeout(() => { for (const x of notes) x.glow = false; drawRecord() }, 1600); whole = { buffer, tail: d.tail, text, mix }; break
    }
    first = false; await calm(); if (again || jumped) break // a control or the position moved, so do that first
    // Is there time for all the rest? An edit should not wait longer than about 5 seconds behind the one before it
    const left = +d.log.match(/(\d+) left/)[1], toCome = +(d.log.match(/(\d+) sounds to come/)?.[1] ?? 0), guess = speed(d)
    const time = Math.min(before.length ? 5 : Infinity, .8 * (playing ? wrap((bar + span) * length / bars - position(), length) : Infinity))
    if (guess(left, toCome) < time) { size = Infinity; continue }
    // If not, the next step takes as many bars as there is time for
    const key = x => `${x.sound} ${x.pitch}`, isDone = x => wrap(x.t - bar, bars) < span, known = new Set(notes.filter(isDone).map(key)), next = playing ? Math.floor(position() / length * bars) - 1 : bar
    const fits = n => { const l = notes.filter(x => !isDone(x) && wrap(x.t - next, bars) < n + 1); return guess(Math.min(left, l.length), Math.min(toCome, new Set(l.map(key).filter(k => !known.has(k))).size)) < time }
    size *= before.length ? 3 : [4, 3, 2].find(k => fits(size * k)) ?? 2
  }
  working = false; running = null; showPlay()
  if (again || jumped && !complete) { const same = again ? again === 'same' : isOther(); again = false; return play(0, silent, same) }
  idle(); settle(); return !failed
}

// ----- Export -----
const title = () => titleIn(editor.score) ?? nameOf(loaded)
const slug = () => title().toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '') || 'song'
function save(blob, name) { const a = document.createElement('a'); a.href = URL.createObjectURL(blob); a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 60000); say(`Saved ${name} (${fileSize(blob.size)})`) }
let exporting = false
const finished = () => new Promise(ok => { const t = setInterval(() => { if (!working) { clearInterval(t); ok() } }, 100) })
async function shareLink() {
  const score = editor.score, link = await toLink(titleIn(score) ? score : `// @title ${title()}\n${score}`), long = link?.length > 2000 ? `. It has ${link.length.toLocaleString('en')} characters, and some apps cut off or refuse links over 2,000` : ''
  if (!link) return say('This score is too long for a link, usually because of its recordings. Download the Strudel score and send that file', true)
  try { await navigator.clipboard.writeText(link); say(`Copied a link to this score${long}`) } catch { history.replaceState(null, '', link); say(`The link is in the address bar now. Copy it from there${long}`) }
}
async function exportAs(format) {
  if (format === 'link') return shareLink()
  if (exporting) return
  if (format === 'score') return save(new Blob([editor.score], { type: 'text/javascript' }), `${slug()}.js`)
  exporting = true; $('export').disabled = true
  try {
    // Finish the render first, whatever state it is in
    if (working) { say('The download starts when the render is done'); await finished() }
    if (whole?.text !== editor.text || whole.mix !== String(picks()) || !complete) { say('Rendering the song for the download'); if (!await play(0, true)) return }
    // What is off is not in the file either, so it can be used to get single sounds. The name says so, in case that was not meant
    save(new Blob([toWav(whole)], { type: 'audio/wav' }), `${slug()}${whole.mix ? '-some-sounds' : ''}.wav`)
  } finally { exporting = false; $('export').disabled = false }
}
const menu = open => { $('formats').hidden = !open; $('export').setAttribute('aria-expanded', open); if (open) $('formats').querySelector('button').focus() }
$('export').onclick = () => menu($('formats').hidden)
$('formats').onclick = e => { const b = e.target.closest('button'); if (b) { menu(false); $('export').focus(); exportAs(b.dataset.format) } }
$('formats').onkeydown = e => { const l = [...$('formats').children], i = l.indexOf(document.activeElement), to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: l.length - 1 }[e.key]; if (to !== undefined) { e.preventDefault(); l[wrap(to, l.length)].focus() } else if (e.key === 'Escape') { menu(false); $('export').focus() } }
document.addEventListener('pointerdown', e => { if (!e.target.closest('.menu')) menu(false) })

// ----- The record or the notes -----
let inNotes = false, ai = null
const roll = createRoll($('roll'), { position: () => length && (playing || rest) ? shown() / length * bars : null, jump: b => jump(b / bars * length), picked: showPicked })
function showPicked() { const s = roll.summary; $('picked-text').textContent = !s ? 'Click a note, drag over some bars, or click a name on the left' : ai?.connected ? `${s}. Your AI knows this as “here”` : s; $('unpick').hidden = !s }
function view(name) { inNotes = name === 'notes'; $('views').parentNode.classList.toggle('notes', inNotes); for (const b of $('views').children) b.setAttribute('aria-pressed', b.dataset.view === name); $('record').hidden = inNotes; $('roll-view').hidden = !inNotes; tip(null, null); showPicked(); fitDisc(); drawRecord() }
$('views').onclick = e => { const name = e.target.dataset.view; if (name) { view(name); remember('view', name) } }
$('unpick').onclick = () => roll.clear(); $('zoom-in').onclick = () => roll.zoom(.7); $('zoom-out').onclick = () => roll.zoom(1 / .7)
new ResizeObserver(() => { const e = $('roll'), ratio = Math.min(devicePixelRatio, 2), { clientWidth: w, clientHeight: h } = e; if (w) { e.width = w * ratio; e.height = h * ratio; roll.resize(w, h, ratio) } }).observe($('roll'))

// ----- The record -----
// Each note is a groove. The sound under the needle (top right) is what you hear
const canvas = $('record'), disc = document.createElement('canvas'), NEEDLE = -Math.PI / 4, COLOURS = ['#f0b429', '#ff6a4d', '#fffaf0', '#63c5b5', '#f59ab5', '#9ccc50', '#7fb2ff', '#d99a5b']; let R = 0
// Theme colours, resolved for the canvas
const colours = new Map(), colour = name => { if (!colours.has(name)) { const e = document.createElement('i'); e.style.color = `var(${name})`; document.body.append(e); colours.set(name, getComputedStyle(e).color); e.remove() } return colours.get(name) }
const circle = (c, r, a = 0, z = TURN) => { c.beginPath(); c.arc(0, 0, Math.max(r, 0), a, z) }
// The record is as big as its place on the page. While it is hidden it keeps the size it had
function fitDisc() { const r = Math.round(canvas.clientWidth * Math.min(devicePixelRatio, 2) / 2); if (!r || r === R) return false; R = r; canvas.width = canvas.height = R * 2; return true }
function drawRecord() {
  soundNames = [...new Set(notes.map(x => x.sound))]; for (const s of alone) if (notes.length && !soundNames.includes(s)) alone.delete(s)
  for (const x of notes) x.off = isOff(x.sound)
  roll.set(notes, bars, s => COLOURS[soundNames.indexOf(s) % COLOURS.length]); drawNames(); if (!inNotes) drawDisc(); drawSeek(); draw()
}
function drawNames() {
  const list = $('names'); if (list.dataset.sounds !== String(soundNames)) {
    list.dataset.sounds = soundNames
    list.replaceChildren(...soundNames.map((s, i) => {
      const l = document.createElement('li'), b = document.createElement('button'), one = document.createElement('button'), dot = document.createElement('i'); dot.style.background = COLOURS[i % COLOURS.length]
      b.append(dot, s); one.textContent = 'S'; one.title = `Play ${s} alone`; one.setAttribute('aria-label', one.title); b.onclick = () => turn(s); one.onclick = () => solo(s); l.append(b, one); return l
    }))
  }
  soundNames.forEach((s, i) => { const [b, one] = list.children[i].children, on = !isOff(s); b.setAttribute('aria-pressed', on); b.title = on ? 'Turn off' : 'Turn on'; one.setAttribute('aria-pressed', alone.has(s)) })
  $('all-on').hidden = !soundNames.some(isOff)
}
/** Turns a sound off or on. What is heard is what counts, so this also ends playing alone */
function turn(s) { const off = soundNames.filter(x => x === s ? !isOff(x) : isOff(x)); allOn(); for (const x of off) muted.add(x); hear() }
function solo(s) { muted.clear(); if (!alone.delete(s)) alone.add(s); hear() }
const hear = () => { drawRecord(); if (playing) play(0, false, true) }
$('all-on').onclick = () => { allOn(); hear() }
function drawDisc() {
  const c = disc.getContext('2d'); disc.width = disc.height = R * 2; c.translate(R, R)
  c.fillStyle = colour('--disc'); circle(c, R * .985); c.fill()
  c.strokeStyle = '#ffffff12'; c.lineWidth = 1; for (let r = R * .36; r < R * .96; r += R * .012) { circle(c, r); c.stroke() }
  const width = R * .57 / Math.max(soundNames.length, 1), angle = t => t / Math.max(bars, 1) * TURN
  for (let i = 0; i < bars; i++) { c.strokeStyle = i % 4 ? '#ffffff10' : '#ffffff38'; const a = angle(i); c.beginPath(); c.moveTo(Math.cos(a) * R * .36, Math.sin(a) * R * .36); c.lineTo(Math.cos(a) * R * .95, Math.sin(a) * R * .95); c.stroke() }
  const range = soundNames.map(s => { const h = notes.filter(x => x.sound === s && isFinite(x.pitch)).map(x => x.pitch); return [Math.min(...h), Math.max(...h)] })
  for (const x of notes) {
    const i = soundNames.indexOf(x.sound), [low, high] = range[i], y = isFinite(x.pitch) && high > low ? (x.pitch - low) / (high - low) : .5, a = angle(x.t)
    c.strokeStyle = x.glow ? '#fff' : COLOURS[i % COLOURS.length]; c.globalAlpha = x.off ? .1 : x.later ? .18 : x.glow ? 1 : Math.min(1, .35 + x.gain * .65); c.lineWidth = Math.max(R * .006, Math.min(width * .3, R * .02)) * (x.glow ? 2 : 1)
    circle(c, R * .94 - width * (i + .85 - y * .7), a, a + Math.max(angle(x.n) * .85, .004)); c.stroke()
  }
  c.globalAlpha = 1; c.fillStyle = '#c8321c'; circle(c, R * .3); c.fill(); c.fillStyle = '#fffaf0'; c.textAlign = 'center'; c.font = `${R * .085}px 'Dela Gothic One', sans-serif`; c.fillText('rekodo', 0, -R * .1)
  c.font = `700 ${R * .05}px 'Zen Kaku Gothic New', sans-serif`; c.fillText(bars ? count(bars, 'bar') : '', 0, R * .16); c.fillStyle = getComputedStyle(document.body).backgroundColor; circle(c, R * .025); c.fill()
}
function draw() {
  if (inNotes) return roll.draw()
  if (!R) return // not on the page yet
  // With reduced motion the record stays still and the needle moves
  const c = canvas.getContext('2d'), turn = length ? shown() / length * TURN : 0
  c.setTransform(1, 0, 0, 1, 0, 0); c.clearRect(0, 0, R * 2, R * 2); c.translate(R, R); c.save(); c.rotate(NEEDLE - (still.matches ? 0 : turn)); c.drawImage(disc, -R, -R); c.restore()
  c.strokeStyle = colour('--rim'); c.lineWidth = Math.max(1.5, R * .008); circle(c, R * .985); c.stroke()
  if (working && isBusy()) {
    c.lineWidth = R * .03; c.lineCap = 'round'
    if (share !== null) { c.strokeStyle = '#ff6a4d'; circle(c, R * .98, -Math.PI / 2, -Math.PI / 2 + share * TURN); c.stroke() }
    if (!still.matches) { c.lineCap = 'butt'; c.strokeStyle = '#fffaf0'; const a = performance.now() / 1800 % 1 * TURN; for (let i = 0; i < 16; i++) { c.globalAlpha = (i + 1) / 16; circle(c, R * .98, a + i * .04, a + (i + 1) * .04); c.stroke() } c.globalAlpha = 1 }
    c.lineCap = 'butt'
  }
  c.rotate(NEEDLE + (still.matches ? turn : 0)); c.strokeStyle = '#fffaf0'; c.lineWidth = Math.max(2, R * .008); c.beginPath(); c.moveTo(R * .35, 0); c.lineTo(R * .99, 0); c.stroke(); c.fillStyle = '#fffaf0'; c.beginPath(); c.arc(R * .35, 0, R * .015, 0, 7); c.fill()
}
const tick = () => { requestAnimationFrame(tick); if (playing && dragged === null) { draw(); showPosition() } else if (working && isBusy()) draw() }

// ----- Position: drag the bar, or turn the record -----
const shown = () => dragged ?? (playing ? position() : rest)
const clock = t => { const s = Math.floor(t + 1e-6); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }
const barBeat = t => { const b = Math.floor(Math.min(t / length, .999999) * bars * 4 + 1e-6); return `bar ${Math.floor(b / 4) + 1}, beat ${b % 4 + 1}` }
const label = t => `${clock(t)}  ${barBeat(t)}`
function showPosition() { if (!length) return; const t = shown(), s = label(t); $('seek').value = t; if ($('now').value !== s) { $('now').value = s; $('seek').setAttribute('aria-valuetext', s) } }
function drawSeek() {
  $('seek').disabled = !length; $('seek').max = length || 1; $('end').textContent = clock(length)
  const p = x => `${(x / bars * 100).toFixed(2)}%`, a = wrap(ready[0], bars), z = a + ready[1], on = 'color-mix(in srgb, var(--ink) 75%, transparent)', off = 'var(--line)'
  $('seek').style.setProperty('--ready', !length ? off : complete ? on : z > bars ? `linear-gradient(90deg, ${on} ${p(z - bars)}, ${off} 0 ${p(a)}, ${on} 0)` : `linear-gradient(90deg, ${off} ${p(a)}, ${on} 0 ${p(z)}, ${off} 0)`); showPosition()
}
function setRegion(r) { region = r; $('unloop').hidden = !r; if (r) $('unloop').textContent = `Stop looping ${r[0] === r[1] ? `bar ${r[0]}` : `bars ${r[0]} to ${r[1]}`}` }
/** Loops some bars, or nothing with null. What plays goes on if it is in there */
function loop(r) { setRegion(r); if (!playing) return; if (isIn(position(), edges()) && !waiting) carryOn(playing.buffer); else jump(edges()[0]) }
$('unloop').onclick = () => loop(null)
/** Plays from a second. If that part is not rendered yet, renders it first. Outside the bars that loop, it ends the loop */
function jump(t) {
  if (region && !isIn(t, edges())) setRegion(null)
  dragged = null; t = Math.min(Math.max(t, 0), length - .01); rest = t
  if (!playing && (!last || last.text !== editor.text || last.mix !== String(picks()))) return working ? showPosition() : play(t)
  start(playing?.buffer ?? last.buffer, t); showPosition(); if (!isReady(t + .25)) { jumped = true; if (!working) play(0, false, isOther()) }
}
const tip = (e, t) => { const b = $('tip'); b.hidden = t === null || !length; if (b.hidden) return; b.textContent = label(t); const h = b.offsetWidth / 2 + 4; b.style.left = Math.min(Math.max(e.clientX, h), innerWidth - h) + 'px'; b.style.top = e.clientY - 14 + 'px' }
const seek = $('seek'), seekTime = e => { const q = seek.getBoundingClientRect(); return Math.min(Math.max((e.clientX - q.left - 10) / (q.width - 20), 0), 1) * length }
seek.oninput = () => { dragged = +seek.value; showPosition(); draw() }
seek.onchange = () => { if (dragged !== null) jump(dragged) }
seek.onpointermove = e => tip({ clientX: e.clientX, clientY: seek.getBoundingClientRect().top + 14 }, dragged ?? seekTime(e)); seek.onpointerleave = seek.onpointercancel = () => tip(null, null)
seek.onpointerup = e => { if (e.pointerType !== 'mouse') tip(null, null); setTimeout(() => { if (dragged !== null) jump(dragged) }) }
seek.onkeydown = e => { const b = length / bars, d = { ArrowLeft: -b / 4, ArrowDown: -b / 4, ArrowRight: b / 4, ArrowUp: b / 4, PageDown: -b * 4, PageUp: b * 4 }[e.key]; if (d) { e.preventDefault(); jump(wrap(shown() + d * (e.shiftKey ? 4 : 1), length)) } else if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); jump(e.key === 'Home' ? 0 : length - b) } }
const angleAt = e => { const q = canvas.getBoundingClientRect(); return Math.atan2(e.clientY - q.top - q.height / 2, e.clientX - q.left - q.width / 2) }, timeAt = e => wrap((still.matches ? 0 : shown() / length) + (angleAt(e) - NEEDLE) / TURN, 1) * length
let grab = null, pulled = false
canvas.onpointerdown = e => { pulled = false; if (e.pointerType === 'touch' || e.button || !length || still.matches) return; grab = { a: angleAt(e), t: shown(), x: e.clientX, y: e.clientY }; canvas.setPointerCapture(e.pointerId) }
canvas.onpointermove = e => {
  if (grab && (pulled ||= Math.hypot(e.clientX - grab.x, e.clientY - grab.y) > 4)) { const a = angleAt(e); let d = a - grab.a; d -= Math.round(d / TURN) * TURN; grab.a = a; grab.t = wrap(grab.t - d / TURN * length, length); dragged = grab.t; showPosition(); draw(); return tip(e, dragged) }
  tip(e, e.pointerType === 'touch' ? null : timeAt(e))
}
canvas.onpointerup = () => { if (grab && pulled) jump(grab.t); grab = null }; canvas.onpointercancel = () => { grab = null; dragged = null }; canvas.onpointerleave = () => { if (!grab) tip(null, null) }
canvas.onclick = e => { if (pulled) return; if (!length) return play(); jump(timeAt(e)) }

// ----- Sliders in the score: slider(value, min, max, step) // label -----
const SLIDER = /(?:(?:const|let)\s+([^\s=]+)\s*=\s*)?\bslider\(\s*(-?[\d.]+)\s*(?:,\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*(?:,\s*(-?[\d.]+)\s*)?)?\)(?:[ \t]*\/\/[ \t]*(.*))?/g
let shape, replayTimer, saveTimer, quiet = false
// Changes the score from a control of the page. These need no Update: a slider plays by itself, and a title is not heard
const change = (...edit) => { quiet = true; editor.replace(...edit); quiet = false }
const slide = (n, v) => { n.value = v; n.style.setProperty('--at', (n.value - n.min) / (n.max - n.min || 1)) }
// Nothing to do if this is what is playing, or what is being rendered right now
const upToDate = () => working ? running === editor.text && runningMix === String(picks()) && !again : complete && last?.text === editor.text && last.mix === String(picks())
const replay = () => { movedAt = performance.now(); clearTimeout(replayTimer); if (playing && !isOther()) replayTimer = setTimeout(() => { if (!upToDate()) play() }, 90) }
function drawControls() {
  const l = [...editor.text.matchAll(SLIDER)], k = JSON.stringify(l.map(x => [x[1], ...x.slice(3)]))
  if (k === shape) return l.forEach((x, i) => { const n = $('controls').querySelectorAll('input')[i]; if (+n.value !== +x[2]) { slide(n, x[2]); n.parentNode.lastChild.value = x[2] } })
  shape = k; $('rows').hidden = !l.length
  $('controls').replaceChildren(...l.map((x, i) => {
    const b = document.createElement('label'), t = document.createElement('span'), n = document.createElement('input'), o = document.createElement('output'), low = +(x[3] ?? 0), high = +(x[4] ?? 1)
    t.textContent = x[6]?.trim() || x[1] || `slider ${i + 1}`; Object.assign(n, { type: 'range', min: low, max: high, step: x[5] ?? (high - low) / 1000 }); slide(n, x[2]); o.value = x[2]
    n.oninput = () => { const y = [...editor.text.matchAll(SLIDER)][i], open = y[0].indexOf('slider(') + 7, a = y.index + open + y[0].slice(open).search(/\S/), v = String(+n.value).replace(/^(-?)0\./, '$1.'); slide(n, n.value); change(a, a + y[2].length, v); o.value = v; replay() }
    n.onpointerdown = () => { held = true }; n.onpointerup = n.onpointercancel = () => { held = false }
    b.append(t, n, o); return b
  }))
}

// ----- Sizes: drag the line between two areas, or move it with the arrow keys. A double click brings back the usual size -----
const sizes = {}, UNITS = { split: '%', sliders: 'px' }, within = (x, low, high) => Math.min(Math.max(x, low), Math.max(low, high))
function resize(name, v) { sizes[name] = v; if (v == null) document.body.style.removeProperty(`--${name}`); else document.body.style.setProperty(`--${name}`, v + UNITS[name]) }
/** at(): the size now. limits(): the smallest and the largest. place(event): where the pointer is, in the unit of the size and growing with it */
function handle(line, name, at, limits, place, keys) {
  const set = v => { resize(name, v === null ? null : within(v, ...limits())); line.setAttribute('aria-valuenow', Math.round(at())) }, done = () => { line.onpointermove = null; line.classList.remove('on'); remember('sizes', { ...sizes }) }
  line.onpointerdown = e => { if (e.button) return; const size = at(), from = place(e); line.setPointerCapture(e.pointerId); line.classList.add('on'); line.onpointermove = e => set(size + place(e) - from) }
  line.onpointerup = line.onpointercancel = done; line.ondblclick = () => { set(null); done() }
  line.onkeydown = e => { const d = keys[e.key]; if (d) { e.preventDefault(); set(at() + d); done() } }
}
const percent = px => px / document.body.clientWidth * 100, sliders = $('controls'), left = document.querySelector('.score')
handle($('split'), 'split', () => percent(left.offsetWidth), () => [percent(360), 100 - percent(320)], e => percent(e.clientX), { ArrowLeft: -2, ArrowRight: 2 })
handle($('rows'), 'sliders', () => sliders.offsetHeight, () => [21, Math.min(sliders.scrollHeight + 1, sliders.offsetHeight + $('editor').offsetHeight - 160)], e => -e.clientY, { ArrowUp: 24, ArrowDown: -24 })

// ----- Editor -----
const isOwn = file => String(file).startsWith('own '), TITLE = /(@title\b[ \t]*)(.*?)[ \t]*(?=@|\*\/|\n|$)/, titleIn = score => score.match(TITLE)?.[2] || undefined, nameOf = file => isOwn(file) ? titleIn(edits.get(file)) ?? 'Untitled' : songs.find(x => x.file === file).name
const FIRST_NOTES = `// @title Untitled
setcps(120 / 60 / 4)
const bars = 4

note("c3 e3 g3 c4").s("sawtooth").lpf(800).gain(.5)
`
const editor = createEditor($('score'), $('paint'), () => {
  drawControls(); showTitle(); clearTimeout(saveTimer); if (!loaded) return
  if (!quiet) edited = true; showPlay()
  if ($('song').value !== loaded) { keep(); listSongs(loaded); remember('last', loaded) } // the first edit of the original
  saveTimer = setTimeout(keep, 400)
})
// `opened` is the number of the song in the editor. `songCount` counts the songs opened so far
let loaded = null, opened = 0, songCount = 0, fromElsewhere = false
const edits = new Map(), keep = () => { clearTimeout(saveTimer); saveTimer = null; const score = editor.score; edits.set(loaded, score); remember(loaded, score); if (isOwn(loaded)) { const o = $('song').selectedOptions[0], name = nameOf(loaded); if (o.text !== name) o.text = name } }
$('score').onkeydown = e => { const cmd = e.ctrlKey || e.metaKey; if (e.key === 'Enter' && cmd) { e.preventDefault(); play() } else if (e.key === 'Tab' && !e.shiftKey && !cmd && !e.altKey) { e.preventDefault(); editor.insert('  ') } }
document.addEventListener('keydown', e => { if (e.key === '.' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); halt() } })
async function addFiles(files) {
  for (const f of files) {
    if (f.size > 30e6) { say(`${f.name} is ${fileSize(f.size)}. The limit is 30 MB`, true); continue }
    const b = await f.arrayBuffer()
    try { await new OfflineAudioContext(1, 1, 48000).decodeAudioData(b.slice()) } catch { say(`${f.name} is not audio that this browser can read`, true); continue }
    const kind = { wav: 'wav', mp3: 'mpeg', ogg: 'ogg', flac: 'flac', m4a: 'mp4' }[f.name.split('.').pop().toLowerCase()] ?? f.type.split('/')[1] ?? 'wav'
    const uri = await new Promise(ok => { const r = new FileReader(); r.onload = () => ok(r.result.replace(/^data:[^,]*/, `data:audio/${kind};base64`)); r.readAsDataURL(f) })
    const name = editor.addAudio(f.name, uri); say(name ? `Added ${f.name}. Play it with s("${name}")` : `Added the contents of ${f.name}`)
  }
}
const box = $('editor'), hasFiles = e => e.dataTransfer?.types.includes('Files')
box.ondragover = e => { if (hasFiles(e)) { e.preventDefault(); box.classList.add('dropping') } }; box.ondragleave = e => { if (!box.contains(e.relatedTarget)) box.classList.remove('dropping') }
box.ondrop = e => { box.classList.remove('dropping'); if (hasFiles(e)) { e.preventDefault(); addFiles(e.dataTransfer.files) } }

// ----- Start -----
const halt = () => { const other = isOther(); silence(); rest = 0; jumped = false; if (other) clear(); showPosition(); draw() }
// Nothing of a song is left in the picture
function clear() { complete = false; length = bars = rest = 0; last = null; notes = []; allOn(); setRegion(null); roll.clear(); $('now').value = '0:00'; $('seek').value = 0; drawRecord() }
$('play').onclick = () => playing ? halt() : play(); $('update').onclick = () => { play(); $('score').focus() }
new ResizeObserver(() => { if (fitDisc()) drawRecord() }).observe(canvas)
matchMedia('(prefers-color-scheme: dark)').onchange = () => { colours.clear(); drawRecord() }; document.fonts.ready.then(drawRecord)
const songs = await fetch('./songs.json').then(r => r.json()); for (const { file } of songs) { const score = await recall(file); if (score != null) edits.set(file, score) }
for (const file of (await saved('readonly', s => s.getAllKeys()) ?? []).filter(isOwn).sort()) { songs.push({ file }); edits.set(file, await recall(file)) }
// An edited song has two entries: the original (./uzu.js) and the edited score (uzu.js). So picking the original always brings it back, and the edits are kept
function listSongs(picked) {
  const examples = songs.filter(x => !isOwn(x.file)).flatMap(({ name, file }) => [new Option(name, './' + file), ...edits.has(file) ? [new Option(`${name} (edited)`, file)] : []]), own = songs.filter(x => isOwn(x.file)).map(({ file }) => new Option(nameOf(file), file))
  const group = (label, l) => { const g = document.createElement('optgroup'); g.label = label; g.append(...l); return g }
  $('song').replaceChildren(...own.length ? [group('My songs', own), group('Examples', examples)] : examples)
  if ([...$('song').options].some(x => x.value === picked)) $('song').value = picked
}
async function open() {
  if (saveTimer) keep()
  const picked = $('song').value, file = picked.replace('./', ''); loaded = null; remember('last', picked)
  const text = picked === file ? edits.get(file) : await fetch(picked, { cache: 'no-cache' }).then(r => r.text()); if ($('song').value !== picked) return
  editor.score = text; loaded = file; opened = playing && source.file === file ? source.song : ++songCount; $('titled').hidden = !isOwn(file); showTitle(); clearTimeout(replayTimer)
  // The song that plays goes on until Update, as in Strudel
  if (playing) { edited = true; showPlay(); if (isOther()) say('The song before is still playing. Press Update to play this one') }
  else { clear(); if (working && starting) play() }
  if (!fromElsewhere) prepare()
}
// Songs added here. Their name is the @title in the score, as in Strudel. The Title field and that line change each other
async function addSong(score) {
  if (saveTimer) keep(); const file = `own ${Date.now().toString(36)}`; songs.push({ file }); edits.set(file, score); remember(file, score); navigator.storage?.persist?.() // ask the browser not to clear them when the disk is full
  listSongs(file); await open()
}
$('new').onclick = () => { if (saveTimer) keep(); const names = new Set(songs.map(x => nameOf(x.file))); let name = 'Untitled', k = 1; while (names.has(name)) name = `Untitled ${++k}`; addSong(FIRST_NOTES.replace('Untitled', name)); $('score').focus() }
function showTitle() { const e = $('title'), name = titleIn(editor.text) ?? ''; if (document.activeElement !== e && e.value !== name) e.value = name }
$('title').oninput = () => {
  const name = $('title').value.replace(/@|\*\//g, ' ').replace(/\s+/g, ' ').trim(), m = editor.text.match(TITLE)
  if (m) { const a = m.index + m[1].length; change(a, a + m[2].length, /\s$/.test(m[1]) ? name : ' ' + name) } else change(0, 0, `// @title ${name}\n`)
}
$('title').onblur = showTitle; $('title').onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); if (e.ctrlKey || e.metaKey) play(); else $('score').focus() } }
$('delete').onclick = () => {
  if (!confirm(`Delete “${nameOf(loaded)}”? It is only saved in this browser, so it will be gone`)) return
  const file = loaded; loaded = null; clearTimeout(saveTimer); saveTimer = null; edits.delete(file); saved('readwrite', s => s.delete(file)); songs.splice(songs.findIndex(x => x.file === file), 1); if (playing) halt(); listSongs(songs.findLast(x => isOwn(x.file))?.file ?? './' + songs[0].file); open()
}
$('song').onchange = open; const before = await recall('last'); listSongs(!before || before.startsWith('./') || edits.has(before) ? before : './' + before)
if (await recall('view') === 'notes') view('notes')
for (const [name, v] of Object.entries(await recall('sizes') ?? {})) resize(name, v)
// A score from a link becomes a song of its own, so it replaces nothing. It is somebody else's, so nothing of it runs or loads before Play
async function openLink() {
  let score; try { score = await fromLink() } catch { say('This link is not whole, so the score could not be opened. Some apps cut off long links', true) }
  history.replaceState(null, '', location.pathname + location.search); if (!score?.trim()) return false
  const known = songs.find(x => isOwn(x.file) && edits.get(x.file) === score); fromElsewhere = true
  if (known) { listSongs(known.file); await open() } else await addSong(score)
  fromElsewhere = false; say(`Opened “${title()}” from a link. Press Play to hear it`); return true
}
addEventListener('hashchange', () => { if (hasLink()) { if (saveTimer) keep(); location.reload() } })
if (!hasLink() || !await openLink()) await open()
tick()

// ----- Numbers for the AI, which cannot hear -----
/** Returns { error } or JSON: the song or some bars of it, its parts, and its sounds alone. The renderer measures them (src/analyze.rs) */
async function analyze(first, last) {
  if (working) await finished()
  if (whole?.text !== editor.text || !complete) if (!await play(0, true)) return { error: outcome.error ?? 'The song did not render' }
  if (last > bars) return { error: `The song has ${count(bars, 'bar')}` }
  const name = title(); say('Measuring the song for your AI'); const r = await ask({ score: editor.score, bars: first ? `${first}-${last}` : 'all' }); if (r.error) return r
  say('Measured the song for your AI'); return `{"song":${JSON.stringify(name)},${r.analysis.slice(1)}`
}

// ----- Connect AI -----
// Browsers stay silent until the first click or key on a page. After a reload, a score from the AI can come before that
const isSilent = () => ac?.state === 'suspended' && !waiting
for (const kind of ['pointerdown', 'keydown']) document.addEventListener(kind, () => { if (isSilent()) ac.resume() }, true)
ai = connectAI({
  get text() { return editor.text }, get score() { return editor.score }, get title() { return title() },
  put(text) { quiet = true; editor.update(text); quiet = false }, // it is rendered right after this, so it needs no Update
  add: text => addSong(editor.expand(titleIn(text) ? text : `// @title From the AI\n${text}`)),
  missing(text) { const [x] = editor.unknown(text); return x && `Line ${x[1]}: this page has no recording ${x[0]}. Keep the ones that get gave you` },
  selection: () => { const s = roll.describe(); return s && last?.text !== editor.text ? `${s}\n(The score was edited after that render)` : s }, changed: showPicked,
  render: () => new Promise(ok => { settled.push(ok); play() }),
  /** Plays from a bar, or loops bars. Returns what is wrong, or nothing */
  async go(first, last) {
    if (!length || working && !playing) { const r = await this.render(); if (r.error) return r.error }
    if (first > bars || last > bars) return `The song has ${count(bars, 'bar')}`
    const t = (first - 1) / bars * length; if (last) setRegion([first, last]); else if (region && !isIn(t, edges())) setRegion(null)
    if (playing) jump(t); else return (await new Promise(ok => { settled.push(ok); play(t) })).error
  },
  analyze, unloop: () => loop(null), songs: () => [...$('song').options].map(o => ({ name: o.text, id: o.value, open: o.selected })), async open(id) { $('song').value = id; await open(); if (isOther()) play() },
  rendering: () => working ? 'The song is still rendering' : outcome.error ? `The last render stopped with an error. ${outcome.error}` : '',
  where: () => !playing ? 'Nothing is playing' : isSilent() ? 'The page is ready to play, but the browser stays silent until someone clicks on it' : `Playing ${barBeat(position())} of ${count(bars, 'bar')}${region ? `, looping bars ${region[0]} to ${region[1]}` : ''}${soundNames.some(isOff) ? `. The person turned these sounds off in the page, not in the score: ${soundNames.filter(isOff).join(', ')}` : ''}`,
})
