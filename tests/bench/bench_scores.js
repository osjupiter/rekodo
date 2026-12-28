// Scores for the benchmark. Also used from the command line:  node bench_scores.js long 60 > long60.js
const base64 = b => { let s = ''; for (let i = 0; i < b.length; i += 3) s += String.fromCharCode(...b.subarray(i, i + 3)); return btoa(s) }
/** A mono 16-bit WAV as a data: URI. f(i, seconds) returns -1 to 1 */
export function wavUri(rate, seconds, f) {
  const n = Math.round(rate * seconds), v = new DataView(new ArrayBuffer(44 + n * 2)), text = (o, s) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)))
  text(0, 'RIFF'); v.setUint32(4, 36 + n * 2, true); text(8, 'WAVEfmt '); v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, rate, true); v.setUint32(28, rate * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true); text(36, 'data'); v.setUint32(40, n * 2, true)
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.max(-1, Math.min(1, f(i, i / rate))) * 32000, true)
  return 'data:audio/wav;base64,' + base64(new Uint8Array(v.buffer))
}
/** One long recording (slow chords with a little noise) under a filter, a reverb and a distortion */
export function longScore(seconds) {
  let q = 1; const noise = () => (q = q * 48271 % 2147483647) / 1073741823.5 - 1, chords = [[110, 165, 220, 277], [98, 147, 196, 247], [87, 131, 175, 220], [98, 147, 220, 294]]
  const take = wavUri(22050, seconds, (i, t) => { const c = chords[Math.floor(t / 4) % 4], e = Math.min(1, t % 4 * 4) * Math.min(1, (4 - t % 4) * 4); return e * c.reduce((a, f) => a + Math.sin(2 * Math.PI * f * t) + .4 * Math.sin(4 * Math.PI * f * t), 0) * .13 + noise() * .03 })
  return `// One ${seconds}-second recording\nconst cutoff = slider(2000, 200, 8000, 1)\nconst reverb = slider(.3, 0, 1, .01)\nconst drive = slider(1, 0, 4, .1)\nconst bars = ${seconds / 2}\nsetcps(.5)\nsamples({ take: '${take}' })\ns("take").slow(${seconds / 2}).lpf(cutoff).room(reverb).roomsize(3).distort(drive).gain(.6)\n`
}
/** Many short recordings, about `megabytes` of text in all */
export function manyScore(recordings, megabytes) {
  const seconds = megabytes * 1e6 / recordings * .75 / 2 / 44100, names = Array.from({ length: recordings }, (_, k) => `take${k}`)
  return `const bars = 16\nsamples({\n${names.map((x, k) => `  ${x}: '${wavUri(44100, seconds, (i, t) => Math.sin(2 * Math.PI * (200 + 37 * k) * t + 3 * Math.sin(t * (50 + k))) * Math.exp(-t * 3) * .8)}',`).join('\n')}\n})\ns("<${names.join(' ')}>*4").lpf(3000).room(.2)\n`
}
if (typeof process !== 'undefined' && process.argv[2] === 'long') process.stdout.write(longScore(+process.argv[3]))
if (typeof process !== 'undefined' && process.argv[2] === 'many') process.stdout.write(manyScore(+process.argv[3], +process.argv[4]))
