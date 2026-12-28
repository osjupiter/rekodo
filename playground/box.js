// Runs rekodo.wasm in a folder that exists only in memory. It cannot reach real files or the network
import { WASI, File, OpenFile, Directory, PreopenDirectory, ConsoleStdout } from './wasi/index.js'

const RETRY_CODE = 75 // exit code for "I need these files first" (src/host.rs)

export class Box {
  constructor(module) { this.module = module; this.root = new PreopenDirectory('.', new Map()); this.onProgress = () => {} }
  /** The listing of a folder. Creates the folder if needed */
  folder(path) {
    let list = this.root.dir.contents
    for (const x of path.split('/')) { if (!list.has(x)) list.set(x, new Directory(new Map())); list = list.get(x).contents }
    return list
  }
  write(path, data) {
    const i = path.lastIndexOf('/'), list = i < 0 ? this.root.dir.contents : this.folder(path.slice(0, i))
    list.set(path.slice(i + 1), new File(typeof data === 'string' ? new TextEncoder().encode(data) : data))
  }
  read(path) { let e = this.root.dir; for (const x of path.split('/')) e = e?.contents?.get(x); return e?.data }
  readText(path) { const b = this.read(path); return b ? new TextDecoder().decode(b) : '' }
  /** Runs once and returns { code, log } */
  async runOnce(args) {
    const log = [], onLine = x => { if (x[0] === '\x01') this.onProgress(...x.slice(1).split(' ').map(Number)); else log.push(x) }
    const wasi = new WASI(['rekodo', ...args], [], [new OpenFile(new File([])), ConsoleStdout.lineBuffered(() => {}), ConsoleStdout.lineBuffered(onLine), this.root], { debug: false })
    const instance = await WebAssembly.instantiate(this.module, { wasi_snapshot_preview1: wasi.wasiImport })
    let code; try { code = wasi.start(instance) } catch (e) { code = -1; log.push(String(e)) }
    return { code, log: log.join('\n') }
  }
  /** Runs until it finishes, calling load() for the files it asks for along the way */
  async run(args, load) {
    for (let k = 0; k < 40; k++) {
      const r = await this.runOnce(args)
      if (r.code !== RETRY_CODE) return r
      const wanted = this.readText('cache/wanted').trim().split('\n').map(x => x.split('\t'))
      for (const [path, data] of await load(wanted, p => this.read(p))) this.write(path, data)
    }
    return { code: 1, log: 'Some sounds could not be loaded' }
  }
}
