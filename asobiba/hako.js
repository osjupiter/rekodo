// rekodo.wasm を、メモリの中だけにあるフォルダで動かす。ほんとうのファイルやネットには触れない
import { WASI, File, OpenFile, Directory, PreopenDirectory, ConsoleStdout } from './wasi/index.js'

const MATSU = 75 // 「ほしいものがある」という終わり方 (src/soto.rs)

export class Hako {
  constructor(mod) { this.mod = mod; this.ne = new PreopenDirectory('.', new Map()) }
  // path の場所に中身を置く。途中のフォルダは作る
  oku(path, b) {
    const v = path.split('/'), na = v.pop(); let m = this.ne.dir.contents
    for (const x of v) { if (!m.has(x)) m.set(x, new Directory(new Map())); m = m.get(x).contents }
    m.set(na, new File(typeof b === 'string' ? new TextEncoder().encode(b) : b))
  }
  yomu(path) { let m = this.ne.dir; for (const x of path.split('/')) m = m?.contents?.get(x); return m?.data }
  moji(path) { const b = this.yomu(path); return b ? new TextDecoder().decode(b) : '' }
  // 1回動かす。{ code, err }
  async ichido(args) {
    let err = []
    const w = new WASI(['rekodo', ...args], [], [new OpenFile(new File([])), ConsoleStdout.lineBuffered(() => {}), ConsoleStdout.lineBuffered(x => err.push(x)), this.ne], { debug: false })
    const i = await WebAssembly.instantiate(this.mod, { wasi_snapshot_preview1: w.wasiImport })
    let code; try { code = w.start(i) } catch (e) { code = -1; err.push(String(e)) }
    return { code, err: err.join('\n') }
  }
  // ほしいものを sagasu でそろえながら、終わるまで動かす
  async ugokasu(args, sagasu) {
    for (let k = 0; k < 40; k++) {
      const r = await this.ichido(args)
      if (r.code !== MATSU) return r
      const iru = this.moji('cache/hoshii').trim().split('\n').map(x => x.split('\t'))
      for (const [p, b] of await sagasu(iru, p => this.yomu(p))) this.oku(p, b)
    }
    return { code: 1, err: '音の素材がそろわなかった' }
  }
}
