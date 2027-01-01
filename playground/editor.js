// The score editor: a plain textarea with a coloured copy of the text drawn behind it.
// Long byte strings (data: URIs, base64) are shown as short tags such as ⟦mp3 11 KB #3⟧.
// The real bytes are kept here and put back whenever the score leaves the editor.
const TAG = /⟦[^⟧\n]*?#(\d+)⟧/g, LONG = 600
// A data: URI, the same thing split into joined pieces (rekodo --strudel writes those), or bare base64
const BYTES = new RegExp(`\\[\\s*'data:[^']*'(?:\\s*,\\s*'[A-Za-z0-9+/=]*')*\\s*\\]\\.join\\(''\\)|(?:data:[\\w.+-]+/[\\w.+-]+(?:;[\\w=.+-]+)*;base64,)?[A-Za-z0-9+/_-]{${LONG},}={0,2}`, 'g')
const NAMES = { mpeg: 'mp3', 'x-wav': 'wav', wave: 'wav', 'vnd.wave': 'wav', 'x-flac': 'flac', mp4: 'm4a', 'x-m4a': 'm4a' }
export const fileSize = n => n < 1e3 ? `${n} B` : n < 1e6 ? `${Math.round(n / 1e3)} KB` : `${(n / 1e6).toFixed(1)} MB`

const COLOURS = /(\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$))|(⟦[^⟧\n]*⟧)|("(?:[^"\\\n]|\\.)*"?|'(?:[^'\\\n]|\\.)*'?|`(?:[^`\\]|\\.)*`?)|\b(const|let|var|function|return|if|else|for|while|do|of|in|new|true|false|null|undefined|typeof|await|switch|case|break|continue|throw|try|catch|finally|default)\b|(?<![\w$.])(\d[\w.]*|\.\d\w*)/g
const escape = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c])
const inString = s => s.split(/(⟦[^⟧\n]*⟧|[<>[\]{}()*~!@?:,%|/]+)/).map((x, i) => !(i % 2) ? escape(x) : x[0] === '⟦' ? `<b>${escape(x)}</b>` : `<i>${escape(x)}</i>`).join('')
const paint = text => {
  let html = '', at = 0
  for (const m of text.matchAll(COLOURS)) {
    const [all, comment, tag, string, word] = m
    html += escape(text.slice(at, m.index)) + (comment ? `<em>${escape(all)}</em>` : tag ? `<b>${escape(all)}</b>` : string ? `<q>${inString(all)}</q>` : word ? `<strong>${all}</strong>` : `<u>${all}</u>`)
    at = m.index + all.length
  }
  return html + escape(text.slice(at)) + '\n'
}

export function createEditor(area, layer, onChange) {
  const bytes = new Map(), ids = new Map()
  const collapse = text => text.length < LONG ? text : text.replace(BYTES, all => {
    let id = ids.get(all); if (!id) { id = ids.size + 1; ids.set(all, id); bytes.set(id, all) }
    const type = all.match(/data:[\w.+-]+\/([\w.+-]+)/)?.[1] ?? 'base64'
    return `⟦${NAMES[type] ?? type} ${fileSize(Math.round(all.length * .75))} #${id}⟧`
  })
  const expand = text => text.replace(TAG, (all, id) => bytes.get(+id) ?? all)
  let queued = false
  const draw = () => { queued = false; layer.innerHTML = paint(area.value); scroll() }
  const scroll = () => { layer.parentNode.style.transform = `translate(${-area.scrollLeft}px,${-area.scrollTop}px)` }
  const changed = () => { if (!queued) { queued = true; requestAnimationFrame(draw) } onChange() }
  // Undo history. The browser's own does not survive text that is set from a script
  let past = [], future = [], current = { text: '', at: [0, 0] }, last = [0, 0], lastKind = '', lastTime = 0
  const record = kind => {
    if (area.value === current.text) return
    const now = Date.now(); if (!/^(insertText|slider)$/.test(kind) || kind !== lastKind || now - lastTime > 800) { past.push({ text: current.text, at: last }); if (past.length > 300) past.shift() }
    lastKind = kind; lastTime = now; future = []; last = [area.selectionStart, area.selectionEnd]; current = { text: area.value, at: last }
  }
  const reveal = () => { const h = parseFloat(getComputedStyle(area).lineHeight), y = area.value.slice(0, area.selectionEnd).split('\n').length * h; if (y < area.scrollTop + h || y > area.scrollTop + area.clientHeight) area.scrollTop = Math.max(0, y - area.clientHeight / 2) }
  const step = (from, to) => {
    if (!from.length) return
    const top = area.scrollTop; to.push({ text: current.text, at: [area.selectionStart, area.selectionEnd] }); current = from.pop(); lastKind = ''; area.value = current.text; area.setSelectionRange(...current.at); last = current.at; area.scrollTop = top; reveal(); changed()
  }
  const put = (text, a, z, kind) => { area.focus(); area.setRangeText(text, a, z, 'end'); record(kind); reveal(); changed() }
  const insert = text => put(text, area.selectionStart, area.selectionEnd, 'insert')
  /** The tag that contains or touches a position: [start, end] */
  const tagAt = (at, inside) => { for (const m of area.value.matchAll(TAG)) { const a = m.index, z = a + m[0].length; if (inside ? a < at && at < z : a <= at && at <= z) return [a, z] } }
  // A tag behaves like one character: the caret cannot stop inside it
  const snap = () => {
    if (document.activeElement !== area) return
    let { selectionStart: a, selectionEnd: z } = area; const s = tagAt(a, true), t = tagAt(z, true)
    if (s || t) {
      if (a === z) a = z = last[0] <= s[0] ? (last[0] === s[0] ? s[1] : s[0]) : last[0] >= s[1] ? (last[0] === s[1] ? s[0] : s[1]) : s[0]
      else { const shrinkStart = a > last[0] && last[0] === s?.[0], shrinkEnd = z < last[1] && last[1] === t?.[1]; if (s) a = shrinkStart ? s[1] : s[0]; if (t) z = shrinkEnd ? t[0] : t[1]; if (a > z) z = a }
      area.setSelectionRange(a, z, area.selectionDirection)
    }
    last = [a, z]
  }
  document.addEventListener('selectionchange', snap); area.addEventListener('selectionchange', snap)
  area.addEventListener('keydown', e => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return
    const key = e.key.toLowerCase(), redo = key === 'y' || key === 'z' && e.shiftKey; if (key === 'z' || key === 'y') { e.preventDefault(); redo ? step(future, past) : step(past, future) }
  })
  area.addEventListener('beforeinput', e => {
    if (e.inputType === 'historyUndo') { e.preventDefault(); return step(past, future) }
    if (e.inputType === 'historyRedo') { e.preventDefault(); return step(future, past) }
    const back = e.inputType === 'deleteContentBackward', at = area.selectionStart
    if (at !== area.selectionEnd || !back && e.inputType !== 'deleteContentForward') return
    const t = tagAt(at); if (!t || at !== t[back ? 1 : 0]) return
    e.preventDefault(); put('', ...t, 'delete')
  })
  area.addEventListener('paste', e => { const text = e.clipboardData.getData('text/plain').replace(/\r\n?/g, '\n'), short = collapse(text); if (short !== text) { e.preventDefault(); insert(short) } })
  const copy = e => {
    const { selectionStart: a, selectionEnd: z } = area, text = area.value.slice(a, z), full = expand(text); if (full === text) return
    e.preventDefault(); e.clipboardData.setData('text/plain', full); if (e.type === 'cut') put('', a, z, 'delete')
  }
  area.addEventListener('copy', copy); area.addEventListener('cut', copy)
  area.addEventListener('input', e => {
    if (e.inputType === 'insertFromDrop') { const short = collapse(area.value); if (short !== area.value) area.value = short }
    if (!e.isComposing) record(e.inputType)
    changed()
  })
  area.addEventListener('compositionend', () => record('compose'))
  area.addEventListener('scroll', scroll, { passive: true }); new ResizeObserver(scroll).observe(area)
  return {
    /** What is on screen, with tags */
    get text() { return area.value },
    /** The complete score, with every byte */
    get score() { return expand(area.value) },
    set score(text) { bytes.clear(); ids.clear(); area.value = collapse(text); area.setSelectionRange(0, 0); past = []; future = []; last = [0, 0]; current = { text: area.value, at: last }; area.scrollTop = area.scrollLeft = 0; draw(); onChange() },
    insert, expand,
    /** Puts another version of this score in its place. Unlike setting `score`, it can be undone */
    update(text) { const top = area.scrollTop; area.setRangeText(collapse(text), 0, area.value.length, 'preserve'); area.scrollTop = top; record('update'); changed() },
    /** The line on screen for a line of the complete score. A recording can take up many lines there, and is one tag here */
    lineOf(line) {
      let hidden = 0
      for (const m of area.value.matchAll(TAG)) { const tag = area.value.slice(0, m.index).split('\n').length + hidden; if (tag >= line) break; hidden += Math.min(line - tag, (bytes.get(+m[1]) ?? '').split('\n').length - 1) }
      return line - hidden
    },
    /** Tags in this text that stand for no recording, as [tag, line] */
    unknown: text => [...text.matchAll(TAG)].filter(m => !bytes.has(+m[1])).map(m => [m[0], text.slice(0, m.index).split('\n').length]),
    replace(a, z, text) { const top = area.scrollTop; area.setRangeText(text, a, z, 'preserve'); area.scrollTop = top; record('slider'); changed() },
    /** Adds an audio file. If the score already mentions it by name, the bytes go there */
    addAudio(fileName, uri) {
      const tag = collapse(uri), quoted = `'${fileName}'`, at = area.value.indexOf(quoted)
      if (at >= 0) { area.setSelectionRange(at + 1, at + quoted.length - 1); insert(tag); return null }
      let name = fileName.replace(/\.\w+$/, '').toLowerCase().replace(/[^a-z0-9]+/g, '').replace(/^\d+/, '') || 'sound', k = 1; const base = name
      while (new RegExp(`\\b${name}\\s*:`).test(area.value)) name = base + ++k
      area.setSelectionRange(0, 0); insert(`samples({ ${name}: '${tag}' })\n`); return name
    },
  }
}
