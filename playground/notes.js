// The note view: the grooves of the record laid out side by side, to pick notes in. What is picked is told to the AI, so that "make this lower" means something.
// Every sound has a lane, in the order and colours of the record. Higher notes are higher in their lane
const NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'], pitchName = p => NAMES[(Math.round(p) % 12 + 12) % 12] + (Math.floor(Math.round(p) / 12) - 1)
const RULER = 22, LABELS = 92, BEATS = 4, NEAR = 5, SHORTEST = 2 // pixels a note is wide at least
const clamp = (x, low, high) => Math.min(Math.max(x, low), Math.max(low, high)), key = x => `${x.t.toFixed(6)} ${x.sound} ${x.pitch}`
const many = (n, word) => `${n.toLocaleString('en')} ${word}${n === 1 ? '' : 's'}`, hasPitch = x => Number.isFinite(x.pitch)
const beat = t => { const b = t * BEATS + 1e-6, n = Math.floor(b / BEATS); return `bar ${n + 1}, beat ${+(b - n * BEATS + 1).toFixed(2)}` }

/** song: { position() in bars or null, jump(bar), picked() } */
export function createRoll(canvas, song) {
  let notes = [], bars = 0, colourOf = () => '#fff', from = 0, span = 1, W = 0, H = 0, dpr = 1, lanes = [], range = new Map(), height = 1
  // What is picked: notes, and the box they were picked with, in bars and lanes. An empty box is a place where nothing plays yet
  let chosen = new Set(), box = null, drag = null, scrolledAt = 0
  const c = canvas.getContext('2d')

  // ----- Where things are -----
  const x = t => LABELS + (t - from) / span * (W - LABELS), timeAt = px => from + (px - LABELS) / (W - LABELS) * span, y = lane => RULER + lane * height, laneOf = n => lanes.indexOf(n.sound), thick = () => clamp(height * .22, 2, 9)
  const top = n => { const [low, high] = range.get(n.sound), h = hasPitch(n) && high > low ? (n.pitch - low) / (high - low) : .5; return y(laneOf(n)) + height * .12 + (1 - h) * (height * .76 - thick()) }
  // A box goes from bar to bar, or from beat to beat where the beats are wide enough to aim at
  const unit = () => (W - LABELS) / span / BEATS > 14 ? 1 / BEATS : 1
  function layout() {
    lanes = [...new Set(notes.map(n => n.sound))]; height = lanes.length ? Math.min((H - RULER) / lanes.length, 72) : 1
    range = new Map(lanes.map(s => { const p = notes.filter(n => n.sound === s && hasPitch(n)).map(n => n.pitch); return [s, [Math.min(...p), Math.max(...p)]] }))
  }
  const see = t => { from = clamp(t, 0, bars - span) }
  function zoom(k, at = from + span / 2) { const now = clamp(span * k, Math.min(1, bars), bars), share = (at - from) / span; span = now; scrolledAt = performance.now(); see(at - share * now); draw() }

  // ----- Drawing -----
  function draw() {
    if (!W) return
    const t = song.position(); if (t !== null && !drag && !chosen.size && !box && performance.now() - scrolledAt > 3000 && (t < from || t > from + span)) see(Math.floor(t))
    c.setTransform(dpr, 0, 0, dpr, 0, 0); c.fillStyle = '#17120a'; c.fillRect(0, 0, W, H); c.font = '12px ui-monospace, monospace'; c.textBaseline = 'middle'
    const bottom = y(lanes.length), width = (W - LABELS) / span, text = (s, a, b, colour = '#fffaf0') => { c.fillStyle = colour; c.fillText(s, a, b) }
    lanes.forEach((_, i) => { if (i % 2) { c.fillStyle = '#ffffff0a'; c.fillRect(LABELS, y(i), W, height) } })
    for (let k = Math.ceil(from / unit()); k * unit() <= from + span; k++) { const b = k * unit(); c.fillStyle = !Number.isInteger(b) ? '#ffffff0d' : b % 4 ? '#ffffff1a' : '#ffffff45'; c.fillRect(Math.round(x(b)), RULER, 1, bottom - RULER) }
    c.save(); c.beginPath(); c.rect(LABELS, RULER, W - LABELS, H - RULER); c.clip()
    if (box) { const edge = [x(box.a), y(box.top), x(box.z) - x(box.a), (box.bottom - box.top + 1) * height]; c.fillStyle = '#ffffff1f'; c.fillRect(...edge); c.strokeStyle = '#fffaf0'; c.setLineDash([4, 3]); c.strokeRect(...edge); c.setLineDash([]) }
    for (const last of [false, true]) for (const n of notes) { // the picked ones on top
      const on = chosen.has(n); if (on !== last || n.t > from + span || n.t + n.n < from) continue
      const at = [x(n.t), top(n), Math.max(n.n * width * .85, SHORTEST), thick()]
      c.globalAlpha = n.off ? .1 : n.later ? .18 : on || n.glow ? 1 : chosen.size ? .4 : Math.min(1, .35 + n.gain * .65); c.fillStyle = n.glow ? '#fff' : colourOf(n.sound); c.fillRect(...at)
      if (on) { c.strokeStyle = '#fff'; c.lineWidth = 1.5; c.strokeRect(at[0] - 1, at[1] - 1, at[2] + 2, at[3] + 2); c.lineWidth = 1 }
    }
    c.globalAlpha = 1; if (t !== null) { c.fillStyle = '#fffaf0'; c.fillRect(x(t) - 1, RULER, 2, bottom - RULER) }
    c.restore()
    const every = [1, 2, 4, 8, 16, 32].find(s => s * width > 34) ?? 64; for (let b = Math.ceil(from / every) * every; b <= from + span && b < bars; b += every) text(String(b + 1), Math.max(x(b), LABELS) + 4, RULER / 2, '#fffaf0aa')
    lanes.forEach((s, i) => { if (height < 11 && i % 2) return; c.fillStyle = colourOf(s); c.fillRect(6, y(i) + height / 2 - 4, 8, 8); text(s.length > 9 ? '…' + s.slice(-8) : s, 20, y(i) + height / 2) })
    if (!notes.length) text('Play the song to see its notes', 16, RULER + 24)
  }

  // ----- Picking -----
  const inBox = b => notes.filter(n => n.t < b.z - 1e-6 && n.t >= b.a - 1e-6 && laneOf(n) >= b.top && laneOf(n) <= b.bottom)
  /** The note at a point, or the closest one if a finger or mouse just missed it */
  function noteAt(px, py) {
    let best, far = NEAR ** 2
    for (const n of notes) { const a = x(n.t), z = a + Math.max(n.n * (W - LABELS) / span * .85, SHORTEST), h = top(n), dx = Math.max(a - px, 0, px - z), dy = Math.max(h - py, 0, py - h - thick()), d = dx * dx + dy * dy; if (d < far || d === far && d === 0) { far = d; best = n } }
    return best
  }
  function pick(list, frame = null) { chosen = new Set(list); box = frame; draw(); song.picked() }
  const point = e => { const q = canvas.getBoundingClientRect(); return [e.clientX - q.left, e.clientY - q.top] }, laneAt = py => clamp(Math.floor((py - RULER) / height), 0, lanes.length - 1)
  canvas.onpointerdown = e => { if (e.button || !notes.length) return; const [px, py] = point(e), adds = e.shiftKey || e.ctrlKey || e.metaKey; drag = { px, py, from, adds, before: adds ? new Set(chosen) : new Set(), kind: py < RULER ? 'ruler' : e.pointerType === 'touch' ? 'scroll' : 'box', moved: false }; canvas.setPointerCapture(e.pointerId) }
  canvas.onpointermove = e => {
    if (!drag) return
    const [px, py] = point(e); if (!(drag.moved ||= Math.hypot(px - drag.px, py - drag.py) > 4)) return
    if (drag.kind === 'scroll') { see(drag.from - (px - drag.px) / (W - LABELS) * span); scrolledAt = performance.now(); return draw() }
    const u = unit(), [l, m] = [drag.px, px].map(p => clamp(timeAt(p), 0, bars) / u).sort((p, q) => p - q), [top, bottom] = drag.kind === 'ruler' ? [0, lanes.length - 1] : [drag.py, py].map(laneAt).sort((p, q) => p - q), b = { a: Math.floor(l) * u, z: Math.min(Math.max(Math.ceil(m), Math.floor(l) + 1) * u, bars), top, bottom }
    chosen = new Set([...drag.before, ...inBox(b)]); box = b; draw()
  }
  canvas.onpointerup = e => {
    if (!drag) return
    const [px, py] = point(e), { kind, moved, adds } = drag; drag = null
    if (moved) { if (kind !== 'scroll') { song.picked(); draw() } return }
    if (kind === 'ruler') return song.jump(clamp(timeAt(px), 0, bars))
    if (px < LABELS && py < y(lanes.length)) { const l = notes.filter(n => laneOf(n) === laneAt(py)); return pick(adds ? [...chosen, ...l] : l) } // the name picks its whole lane
    const n = noteAt(px, py); if (!n) { if (!adds) pick([]); return }
    if (adds) { const l = new Set(chosen); if (!l.delete(n)) l.add(n); pick(l) } else pick([n])
  }
  canvas.onpointercancel = () => { drag = null; box = null; draw() }
  canvas.addEventListener('wheel', e => {
    if (!notes.length) return
    if (e.ctrlKey || e.metaKey) { e.preventDefault(); return zoom(Math.exp(clamp(e.deltaY, -100, 100) / 300), timeAt(point(e)[0])) }
    const before = from; see(from + (e.deltaX || e.deltaY) / (W - LABELS) * span); scrolledAt = performance.now(); if (from !== before) { e.preventDefault(); draw() }
  }, { passive: false })
  canvas.onkeydown = e => {
    const cmd = e.ctrlKey || e.metaKey, move = { ArrowLeft: -span / 4, ArrowRight: span / 4, PageUp: -span, PageDown: span, Home: -bars, End: bars }[e.key]
    if (cmd && e.key.toLowerCase() === 'a') pick(notes); else if (e.key === 'Escape') pick([]); else if (e.key === '+' || e.key === '=') zoom(.7); else if (e.key === '-') zoom(1 / .7)
    else if (move && !cmd) { see(from + move); scrolledAt = performance.now(); draw() } else return
    e.preventDefault()
  }

  // From the start of the first note to the start of the last one, and all of the box
  const edges = () => [...chosen].reduce(([a, z], n) => [Math.min(a, n.t), Math.max(z, n.t + 1e-3)], box ? [box.a, box.z] : [Infinity, -Infinity])
  const inBars = () => { const [a, z] = edges(), i = Math.floor(a + 1e-6) + 1, j = Math.max(i, Math.ceil(z - 1e-6)); return i === j ? `bar ${i}` : `bars ${i} to ${j}` }
  return {
    draw, zoom,
    clear: () => pick([]),
    resize(width, tall, ratio) { W = width; H = tall; dpr = ratio; layout(); draw() },
    /** A new list of notes. What was picked stays picked, and where those notes are gone, what the same sounds play there now takes their place */
    set(list, length, colour) {
      const old = [...chosen], known = new Set(old.map(key)), before = new Set(notes.map(key)), start = n => `${n.t.toFixed(6)} ${n.sound}`, [a, z] = edges(), sounds = new Set(old.map(n => n.sound)); if (length !== bars) { bars = length; span = bars || 1; from = 0 }
      if (!list.length) box = null
      notes = list; colourOf = colour; layout(); see(from)
      const now = new Set(notes.map(key)), moved = new Set(old.filter(n => !now.has(key(n))).map(start)) // gone, but perhaps only at another pitch
      let l = notes.filter(n => known.has(key(n)) || moved.has(start(n)) && !before.has(key(n))); if (!l.length && old.length) l = notes.filter(n => sounds.has(n.sound) && n.t >= a - 1e-6 && n.t < z - 1e-6); chosen = new Set(l); draw(); if (old.length) song.picked()
    },
    /** One line for the page, or '' */
    get summary() { return chosen.size ? `${many(chosen.size, 'note')} in ${inBars()}` : box ? `An empty place in ${inBars()}` : '' },
    /** All of it for the AI, or '' */
    describe(most = 60) {
      if (!chosen.size && !box) return ''
      if (!chosen.size) return `Selected in the page: an empty place from ${beat(box.a)} to the end of ${beat(box.z - 1 / BEATS)}, on ${lanes.slice(box.top, box.bottom + 1).join(' and ')}`
      const l = [...chosen].sort((p, q) => p.t - q.t), length = n => +(n.n * BEATS).toFixed(3)
      return [`Selected in the page: ${many(l.length, 'note')} in ${inBars()}`,
        ...l.slice(0, most).map(n => `  ${beat(n.t)}: ${n.sound}${hasPitch(n) ? ` ${pitchName(n.pitch)}` : ''}, ${length(n)} ${length(n) === 1 ? 'beat' : 'beats'} long`), ...l.length > most ? [`  and ${l.length - most} more`] : []].join('\n')
    },
  }
}
