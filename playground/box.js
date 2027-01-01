// Runs rekodo.wasm with files that exist only in memory. It cannot reach real files or the network
const RETRY_CODE = 75 // exit code for "I need these files first" (src/host.rs)
const UNUSED = 48e6   // how many bytes of cache to keep that the last render had no use for

// The runner and its modules are fetched once and started from memory, so a new one starts fast and also works offline
const modules = new Map()
const load = url => { const u = new URL(url); if (!modules.has(u.href)) modules.set(u.href, fetchModule(u)); return modules.get(u.href) }
async function fetchModule(url) {
  const r = await fetch(url); if (!r.ok) throw new Error(`Could not load ${url.pathname} (${r.status})`)
  let text = await r.text()
  for (const x of new Set([...text.matchAll(/\bfrom\s*["'](\.[^"']+)["']/g)].map(m => m[1]))) { const to = await load(new URL(x, url)); text = text.replaceAll(`"${x}"`, `"${to}"`).replaceAll(`'${x}'`, `'${to}'`) }
  return URL.createObjectURL(new Blob([text], { type: 'text/javascript' }))
}

export class Box {
  constructor(module) { this.module = module; this.files = new Map(); this.used = new Map(); this.runs = 0; this.onProgress = () => {}; this.next = this.runner(); this.next.catch(() => {}) }
  async runner() { return new Worker(await load(new URL('./runner.js', import.meta.url)), { type: 'module' }) }
  write(path, data) { this.files.set(path, typeof data === 'string' ? new TextEncoder().encode(data) : data); this.used.set(path, this.runs) }
  read(path) { return this.files.get(path) }
  readText(path) { const b = this.read(path); return b ? new TextDecoder().decode(b) : '' }
  /** Hands a file over and forgets it */
  take(path) { const b = this.files.get(path); this.files.delete(path); this.used.delete(path); return b }
  /** Runs once and returns { code, log } */
  async runOnce(args) {
    const worker = await this.next, files = [...this.files]; this.files = new Map(); this.runs++
    const r = await new Promise((ok, fail) => {
      worker.onmessage = ({ data: d }) => d.progress ? this.onProgress(...d.progress) : ok(d)
      worker.onerror = e => fail(new Error(`The renderer stopped (${e.message ?? 'unknown error'}). Reload the page to go on`))
      worker.postMessage({ module: this.module, args, files }, [...new Set(files.map(x => x[1].buffer))])
    }).finally(() => { worker.terminate(); this.next = this.runner(); this.next.catch(() => {}) })
    for (const [path, data, touched] of r.files) { this.files.set(path, data); if (touched || !this.used.has(path)) this.used.set(path, this.runs) }
    for (const path of this.used.keys()) if (!this.files.has(path)) this.used.delete(path)
    return { code: r.code, log: r.log }
  }
  /** Drops cached files that this render did not need, oldest first. Instruments stay, because sounds.js keeps their index */
  tidy(since) {
    let room = UNUSED; const old = [...this.files].filter(([path]) => path.startsWith('cache/') && this.used.get(path) < since).sort((a, b) => this.used.get(b[0]) - this.used.get(a[0]))
    for (const [path, data] of old) if ((room -= data.byteLength) < 0) this.take(path)
  }
  /** Runs until it finishes, calling load() for the files it asks for along the way. Also returns how many sounds it asked for, and the seconds until all of them were here */
  async run(args, load, tidy = true) {
    const since = this.runs + 1, began = performance.now(); let sounds = 0, waited = 0
    for (let k = 0; k < 40; k++) {
      const r = await this.runOnce(args)
      if (r.code !== RETRY_CODE) { if (!r.code && tidy) this.tidy(since); return { ...r, sounds, waited } }
      const wanted = this.readText('cache/wanted').trim().split('\n').map(x => x.split('\t'))
      for (const [path, data] of await load(wanted, p => this.read(p))) this.write(path, data)
      sounds += wanted.filter(x => x[0] && x[0] !== 'fetch').length; waited = (performance.now() - began) / 1000
    }
    return { code: 1, log: 'Some sounds could not be loaded' }
  }
}
