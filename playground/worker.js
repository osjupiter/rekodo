// Runs rekodo.wasm off the main thread and returns the audio and the list of notes
import { Box } from './box.js'

let box, current; const waiting = new Map(); let count = 0
const address = './rekodo.wasm'
const ready = WebAssembly.compileStreaming(fetch(address)).catch(async () => {
  const r = await fetch(address); if (!r.ok) throw new Error(`Could not load the renderer (${r.status}). Reload the page to try again`)
  return WebAssembly.compile(await r.arrayBuffer())
}).then(m => {
  box = new Box(m)
  box.onProgress = (...progress) => postMessage({ progress, id: current })
  postMessage({ ready: true })
})
// Only the page can decode audio files, so ask it and wait
const load = (wanted, read) => new Promise((ok, fail) => {
  const ask = ++count; waiting.set(ask, { ok, fail })
  postMessage({ ask, id: current, wanted: wanted.map(([kind, path, source, rate, label]) => ({ kind, path, source, rate, label, data: kind === 'decode' && !/^https?:/.test(source) ? read(source) : null })) })
})
const run = async (args, tidy) => { const r = await box.run(args, load, tidy); if (r.code) throw new Error(r.log); return r }

// 24-bit stereo WAV (44 bytes of header) to one array of floats per channel. Exact, so the page can turn it back into the same WAV
function channels(wav) {
  const n = (wav.length - 44) / 6, l = new Float32Array(n), r = new Float32Array(n)
  for (let i = 0, k = 44; i < n; i++, k += 6) { l[i] = (wav[k] << 8 | wav[k + 1] << 16 | wav[k + 2] << 24) / 2147483648; r[i] = (wav[k + 3] << 8 | wav[k + 4] << 16 | wav[k + 5] << 24) / 2147483648 }
  return [l, r]
}
async function render({ args }) {
  // Sounds that play alone get a mix of their own. So the mix of the whole song is still there afterwards, and going back to it takes no time
  const alone = args.includes('--only'), out = alone ? 'alone.wav' : 'out.wav', { log, sounds, waited } = await run(['song.js', out, ...args], !alone)
  // The page repeats the song and never plays what rings after it, so that part is only for the export
  const all = channels(box.take(out)), n = +box.readText('cache/length')
  return { channels: all.map(x => x.slice(0, n)), tail: all.map(x => x.slice(n)), notes: box.readText('cache/notes'), log, sounds, waited }
}
// Measures the song, a few seconds at a time, so that a render that is asked for meanwhile does not wait for all of it. What was measured is kept
let renders = 0
async function analyze({ bars }) {
  for (const mine = renders; ;) {
    await run(['song.js', 'out.wav', '--analyze', bars], false); const r = box.readText('cache/analysis'); if (r !== 'more') return r
    if (renders !== mine) throw new Error('The song changed while it was measured. Try again')
  }
}
// One render at a time
ready.catch(() => {}); let last = Promise.resolve()
onmessage = ({ data: d }) => {
  if (d.ask) { const w = waiting.get(d.ask); waiting.delete(d.ask); return d.error ? w.fail(new Error(d.error)) : w.ok(d.files) }
  if (!d.report && !d.bars) renders++
  last = last.then(async () => {
    if (d.report) return postMessage({ id: d.id, files: [...(box?.files ?? [])].map(([path, b]) => [path, b.byteLength, b.buffer.byteLength]) })
    try {
      current = d.id; await ready; box.write('song.js', d.score)
      if (d.bars) return postMessage({ id: d.id, analysis: await analyze(d) })
      const r = await render(d); postMessage({ id: d.id, ...r }, [...r.channels, ...r.tail].map(x => x.buffer))
    } catch (e) { postMessage({ id: d.id, error: e.message ?? String(e) }) }
  })
}
