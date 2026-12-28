// Renders each line of audio.txt with the real Strudel into /tmp/audio/:  bun audio.mjs audio.txt [line numbers…]
import { readFileSync, mkdirSync } from 'node:fs'
const { render, wav } = await import('./strudel.mjs'); const [file, ...only] = process.argv.slice(2), dir = process.env.AUDIO ?? '/tmp/audio'; mkdirSync(dir, { recursive: true })
for (const [i, line] of readFileSync(file, 'utf8').trim().split('\n').entries()) if (!only.length || only.includes(String(i + 1))) try { wav(`${dir}/${i + 1}.strudel.wav`, await render(line.replace(/^.*?\| /, ''), { cycles: 2, tail: 1, log: x => /cannot play/.test(x) && console.log(i + 1, x) })) } catch (e) { console.log(i + 1, 'Strudel:', e.message) }
process.exit(0)
