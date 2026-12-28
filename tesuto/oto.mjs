// oto.txt の1行ごとに、本物のStrudelの音を /tmp/oto/ に書き出す:  bun oto.mjs oto.txt [行番号…]
import { readFileSync, mkdirSync } from 'node:fs'
const { narasu, wav } = await import('./hon.mjs'); const [f, ...dake] = process.argv.slice(2); mkdirSync(process.env.OTO ?? '/tmp/oto', { recursive: true })
for (const [i, g] of readFileSync(f, 'utf8').trim().split('\n').entries()) if (!dake.length || dake.includes(String(i + 1))) try { wav(`${process.env.OTO ?? '/tmp/oto'}/${i + 1}.hon.wav`, await narasu(g.replace(/^.*?\| /, ''), { cycles: 2, tail: 1, iu: x => /鳴らせない/.test(x) && console.log(i + 1, x) })) } catch (e) { console.log(i + 1, 'ほんもの:', e.message) }
process.exit(0)
