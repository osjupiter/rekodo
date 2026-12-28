// Exports a Strudel song to WAV from the command line, played by the real Strudel
//   bun export.mjs song.js [out.wav] [--cycles 36] [--from 0] [--loop] [--tail 4] [--only NAME,…]
//   --cycles defaults to the length of arrange (one round)   --loop makes one round whose end joins its start (the tail wraps around)
import { parseArgs } from 'node:util'
import { readFileSync } from 'node:fs'
const { values: o, positionals: [src, dst = src?.replace(/\.js$/, '') + '.wav'] } = parseArgs({ allowPositionals: true, options: { cycles: { type: 'string' }, from: { type: 'string', default: '0' }, tail: { type: 'string', default: '4' }, only: { type: 'string' }, loop: { type: 'boolean', default: false } } })
if (!src) { console.error('usage: bun export.mjs song.js [out.wav] [--cycles N] [--from N] [--loop] [--tail SECONDS] [--only NAME,…]'); process.exit(1) }
const { render, wav } = await import('./strudel.mjs'); const ch = await render(readFileSync(src, 'utf8'), { cycles: o.cycles, from: +o.from, tail: +o.tail, only: o.only, log: console.log })
let n = ch[0].length; if (o.loop) { const b = n - Math.round(+o.tail * 48000); for (const c of ch) for (let k = b; k < n; k++) c[k - b] += c[k]; n = b }
const p = wav(dst, ch, n); console.log(`${dst}  ${(n / 48000).toFixed(2)} s  peak ${p.toFixed(1)} dB${p > 0 ? '  clipping!' : ''}`); process.exit(0)
