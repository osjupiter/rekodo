// Strudelの曲をコマンドラインからWAVに書き出す (本物のStrudelで鳴らす)
//   bun export.mjs 曲.js [出力.wav] [--cycles 36] [--from 0] [--loop] [--tail 4] [--dake 音の名前,…]
//   --cycles 省略時は arrange の長さ(1周ぶん)   --loop 頭と終わりがつながる1周(余韻を頭に回す)
import { parseArgs } from 'node:util'
import { readFileSync } from 'node:fs'
const { values: o, positionals: [src, dst = src?.replace(/\.js$/, '') + '.wav'] } = parseArgs({ allowPositionals: true, options: { cycles: { type: 'string' }, from: { type: 'string', default: '0' }, tail: { type: 'string', default: '4' }, dake: { type: 'string' }, loop: { type: 'boolean', default: false } } })
if (!src) { console.error('使い方: bun export.mjs 曲.js [出力.wav] [--cycles N] [--from N] [--loop] [--tail 秒] [--dake 名前,…]'); process.exit(1) }
const { narasu, wav } = await import('./hon.mjs'); const ch = await narasu(readFileSync(src, 'utf8'), { cycles: o.cycles, from: +o.from, tail: +o.tail, dake: o.dake, iu: console.log })
let n = ch[0].length; if (o.loop) { const b = n - Math.round(+o.tail * 48000); for (const c of ch) for (let k = b; k < n; k++) c[k - b] += c[k]; n = b }
const p = wav(dst, ch, n); console.log(`${dst}  ${(n / 48000).toFixed(2)}秒  最大音量 ${p.toFixed(1)}dB${p > 0 ? '  ※音割れ' : ''}`); process.exit(0)
