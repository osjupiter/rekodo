// Runs rekodo.wasm once, in a worker of its own that box.js throws away afterwards.
// WebAssembly memory never shrinks and is only given back when the browser gets around to it. Ending the worker gives it back at once
import { WASI, File, OpenFile, Directory, PreopenDirectory, ConsoleStdout } from './wasi/index.js'

const own = b => b.byteLength === b.buffer.byteLength ? b.buffer : b.slice().buffer
onmessage = async ({ data: { module, args, files } }) => {
  const root = new PreopenDirectory('.', new Map()), touched = new Set(), log = []
  const folder = parts => { let list = root.dir.contents; for (const x of parts) { if (!list.has(x)) list.set(x, new Directory(new Map())); list = list.get(x).contents } return list }
  folder(['cache']); for (const [path, data] of files) { const p = path.split('/'), name = p.pop(); folder(p).set(name, new File(own(data))) }
  // Remember which files this run looks at, so that the rest can be dropped some day
  const find = root.dir.get_entry_for_path; Directory.prototype.get_entry_for_path = function (path) { const r = find.call(this, path); if (r.entry instanceof File) touched.add(r.entry); return r }
  const onLine = x => {
    if (x[0] !== '\x01') return log.push(x)
    const [done, total, ...name] = x.slice(1).split(' '); postMessage({ progress: [+done, +total, ...name] })
  }
  const wasi = new WASI(['rekodo', ...args], [], [new OpenFile(new File([])), ConsoleStdout.lineBuffered(() => {}), ConsoleStdout.lineBuffered(onLine), root], { debug: false })
  let code; try { code = wasi.start(await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasi.wasiImport })) } catch (e) { code = -1; log.push(String(e)) }
  const out = [], list = (contents, at) => { for (const [name, e] of contents) if (e instanceof Directory) list(e.contents, `${at}${name}/`); else out.push([at + name, new Uint8Array(own(e.data)), touched.has(e)]) }
  list(root.dir.contents, '')
  postMessage({ code, log: log.join('\n'), files: out }, [...new Set(out.map(x => x[1].buffer))])
}
