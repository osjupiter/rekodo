// Downloads and decodes the sounds rekodo asks for
const RATE = 48000
const download = async (url, range) => {
  const name = url.split('/').slice(-2).join('/'); let r
  try { r = await fetch(url.replaceAll('#', '%23').replaceAll(' ', '%20'), range ? { headers: { Range: range } } : {}) } catch { throw new Error(`Could not download ${name}. Check your connection and try again`) }
  if (!r.ok) throw new Error(`Could not download ${name} (${r.status})`)
  return new Uint8Array(await r.arrayBuffer())
}
// Wavetables are read at the rate written in the WAV file, without resampling
const ownRate = b => {
  const v = new DataView(b.buffer, b.byteOffset)
  if (String.fromCharCode(...b.subarray(0, 4)) !== 'RIFF') return RATE
  for (let i = 12; i + 16 < b.length;) { const size = v.getUint32(i + 4, true); if (v.getUint32(i) === 0x666d7420) return v.getUint32(i + 12, true); i += 8 + size + (size & 1) }
  return RATE
}
const decode = async (b, rate) => new OfflineAudioContext(2, 1, rate || ownRate(b)).decodeAudioData(b.slice().buffer)
const bytes = f => new Uint8Array(f.buffer, f.byteOffset, f.byteLength)
// Layout: channel count (4 bytes), then each channel as 32-bit floats
async function decoded({ source, rate, label, data }) {
  const b = data ?? await download(source); let a
  try { a = await decode(b, +rate) } catch { throw new Error(`Cannot read the recording "${label || source}". It is damaged, or not a format this browser can play`) }
  const n = Math.min(a.numberOfChannels, 2), o = new Uint8Array(4 + n * a.length * 4); o[0] = n
  for (let c = 0; c < n; c++) o.set(bytes(a.getChannelData(c)), 4 + c * a.length * 4)
  return o
}
// Soundfonts. gm_piano:3 is the third variation in the list
const index = []
async function font(id) {
  const [name, number] = id.split(':'), list = (await import('./gm.mjs')).default[name]
  if (!list) throw new Error(`There is no instrument called ${id}`)
  const text = new TextDecoder().decode(await download(`https://raw.githubusercontent.com/felixroos/webaudiofontdata/master/sound/${list[Math.trunc(number || 0) % list.length]}.js`))
  return Promise.all(text.split('zones')[1].split('{').slice(1).map(async (zone, i) => {
    const get = k => +zone.match(new RegExp(k + '\\s*:\\s*(-?[\\d.]+)'))[1], file = zone.match(/\bfile\s*:\s*'([^']+)'/)[1]
    const a = await decode(Uint8Array.from(atob(file), c => c.charCodeAt()), RATE), ch = Math.min(a.numberOfChannels, 2), o = new Float32Array(a.length * ch)
    for (let c = 0; c < ch; c++) { const d = a.getChannelData(c); for (let j = 0; j < d.length; j++) o[j * ch + c] = d[j] }
    const rate = get('sampleRate'), start = get('loopStart'), end = get('loopEnd'), loops = start > 1 && start < end, path = `${id.replace(':', '_')}_${i}.f32`
    index.push([id, 'font', get('keyRangeLow'), get('keyRangeHigh'), (get('originalPitch') - 100 * get('coarseTune') - get('fineTune')) / 100, loops ? start / rate : 0, loops ? end / rate : 0, ch, path].join(' '))
    return ['sounds/' + path, bytes(o)]
  }))
}
const fonts = new Set()
/** Gets everything rekodo asked for, as [path, contents] pairs */
export async function loadSounds(wanted, onStep) {
  const files = [], queue = wanted.filter(x => x.kind), total = queue.length; let done = 0
  const one = async x => {
    if (x.kind === 'fetch') files.push([x.path, await download(x.source, x.rate)])
    if (x.kind === 'decode') files.push([x.path, await decoded(x)])
    if (x.kind === 'font') { if (fonts.has(x.path)) throw new Error(`Cannot read the instrument ${x.path}`); files.push(...await font(x.path)); fonts.add(x.path) }
    done++
  }
  await Promise.all(Array.from({ length: 8 }, async () => { for (let x; x = queue.shift();) { onStep(Math.min(done + 1, total), total, x.label ?? (x.kind === 'font' ? x.path : '')); await one(x) } }))
  if (wanted.some(x => x.kind === 'font')) files.push(['sounds/index.txt', new TextEncoder().encode(index.join('\n') + '\n')])
  return files
}
