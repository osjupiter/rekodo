// Runs rekodo.wasm off the main thread and returns the audio and the list of notes
import { Box } from './box.js'

let box; const waiting = new Map(); let count = 0
const ready = WebAssembly.compileStreaming(fetch('./rekodo.wasm')).catch(async () => WebAssembly.compile(await (await fetch('./rekodo.wasm')).arrayBuffer())).then(m => {
  box = new Box(m)
  box.onProgress = (done, total) => postMessage({ progress: { done, total } })
})
// Only the page can decode audio files, so ask it and wait
const load = (wanted, read) => new Promise((ok, fail) => {
  const ask = ++count; waiting.set(ask, { ok, fail })
  postMessage({ ask, wanted: wanted.map(([kind, path, source, rate, label]) => ({ kind, path, source, rate, label, data: kind === 'decode' && !/^https?:/.test(source) ? read(source) : null })) })
})
const run = async args => { const r = await box.run(args, load); if (r.code) throw new Error(r.log); return r.log }

// 24-bit stereo WAV (44 bytes of header) to one array of floats per channel. Exact, so the page can turn it back into the same WAV
function channels(wav) {
  const n = (wav.length - 44) / 6, l = new Float32Array(n), r = new Float32Array(n)
  for (let i = 0, k = 44; i < n; i++, k += 6) { l[i] = (wav[k] << 8 | wav[k + 1] << 16 | wav[k + 2] << 24) / 2147483648; r[i] = (wav[k + 3] << 8 | wav[k + 4] << 16 | wav[k + 5] << 24) / 2147483648 }
  return [l, r]
}
async function render({ args }) {
  const log = await run(['song.js', 'out.wav', ...args])
  return { channels: channels(box.take('out.wav')), notes: box.readText('cache/notes'), log }
}
onmessage = async ({ data: d }) => {
  if (d.report) return postMessage({ id: d.id, files: [...box.files].map(([path, b]) => [path, b.byteLength, b.buffer.byteLength]) })
  if (d.ask) { const w = waiting.get(d.ask); waiting.delete(d.ask); return d.error ? w.fail(new Error(d.error)) : w.ok(d.files) }
  try {
    await ready; box.write('song.js', d.score)
    const r = await render(d); postMessage({ id: d.id, ...r }, r.channels.map(x => x.buffer))
  } catch (e) { postMessage({ id: d.id, error: e.message ?? String(e) }) }
}
