// A link that holds the whole score, as in Strudel: packed, and behind the #, which browsers do not send to any server. So nothing is stored anywhere
const MARK = '#score=', LONGEST = 30000, MOST = 5e6 // characters in a link, and in a score from one
const through = (data, stream) => new Response(new Blob([data]).stream().pipeThrough(stream))

/** The link, or null if the score is too long for one. Recordings usually are */
export async function toLink(score) {
  const b = new Uint8Array(await through(score, new CompressionStream('deflate-raw')).arrayBuffer()); if (b.length * 4 / 3 > LONGEST) return null
  return location.origin + location.pathname + MARK + btoa(Array.from(b, x => String.fromCharCode(x)).join('')).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '')
}
export const hasLink = () => location.hash.startsWith(MARK)
/** The score in the address of this page. Fails if the link is not whole */
export async function fromLink() {
  const b = Uint8Array.from(atob(location.hash.slice(MARK.length).replaceAll('-', '+').replaceAll('_', '/')), x => x.charCodeAt(0)), reader = new Blob([b]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader(), parts = []; let size = 0
  for (;;) { const { done, value } = await reader.read(); if (done) break; if ((size += value.length) > MOST) throw new Error('too long'); parts.push(value) } // a short link can unpack to gigabytes
  return new TextDecoder('utf-8', { fatal: true }).decode(await new Blob(parts).arrayBuffer()).replace(/\r\n?/g, '\n')
}
