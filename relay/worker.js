// The relay behind Connect AI. It passes encrypted messages between an AI, which has only curl, and one open rekodo page.
// The key is made in the page and never comes here, so nobody can read a score from this side. A message is only ever in memory, on its way through.
// What a room stores: when its page was last there, how long it has waited for answers, when its last messages came, and how many bytes went through. All of it is gone when the room ends
import { DurableObject } from 'cloudflare:workers'

// ----- Numbers to change: LIMITS in wrangler.toml overrides these -----
const LIMITS = {
  awayMinutes: 30,    // a room stays while its page is open, and this long after the page was last there
  lifeMinutes: 480,   // it ends after this long in any case
  messageMB: 2,       // one score, or one answer
  perMinute: 30,      // messages in one room
  totalMB: 50,        // everything that may pass through one room, both ways
  answerSeconds: 90,  // how long curl waits for the page
  waitMinutes: 60,    // all the waiting for answers in one room. Cloudflare counts the time a room is awake, and a page that never answers keeps it awake
}
const limits = env => ({ ...LIMITS, ...env.LIMITS }), MINUTE = 60e3

const text = (status, message, headers = {}) => new Response(message + '\n', { status, headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store', ...headers } })
const bytes = s => new TextEncoder().encode(s), hex = b => Array.from(new Uint8Array(b), x => x.toString(16).padStart(2, '0')).join('')
const pages = env => env.PAGES.split(/\s+/).filter(Boolean)

// ----- Rooms without a list of rooms -----
// A room's name says when it ends and is signed, so a made-up or old name is turned away here and never starts a Durable Object.
// The ticket is a second signature. Only the page that made the room gets it, and only it opens the page's side. The AI knows the name but not the ticket
async function sign(env, what) {
  const key = await crypto.subtle.importKey('raw', bytes(env.TURNSTILE_SECRET), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
  return hex(await crypto.subtle.sign('HMAC', key, bytes(what)))
}
const same = (a, b) => { const x = bytes(a), y = bytes(b); return x.length === y.length && crypto.subtle.timingSafeEqual(x, y) }
const endOf = room => parseInt(room.slice(0, 8), 16) * 1000
async function newRoom(env) {
  const end = Math.floor((Date.now() + limits(env).lifeMinutes * MINUTE) / 1000), name = end.toString(16).padStart(8, '0') + hex(crypto.getRandomValues(new Uint8Array(12)))
  const room = name + (await sign(env, `room ${name}`)).slice(0, 16); return { room, ticket: await sign(env, `page ${room}`), end: end * 1000, messageMB: limits(env).messageMB, perMinute: limits(env).perMinute }
}
const isRoom = async (env, room) => same(room.slice(32), (await sign(env, `room ${room.slice(0, 32)}`)).slice(0, 16)) && Date.now() < endOf(room)

// ----- The check for people, in a frame of the relay's own -----
// Turnstile's script runs here and not in the rekodo page, because a script in that page could read the key
function checkPage(env, page) {
  const nonce = hex(crypto.getRandomValues(new Uint8Array(12))), turnstile = 'https://challenges.cloudflare.com'
  return new Response(`<!DOCTYPE html>
<meta charset="utf-8"><title>Check</title><style>:root { color-scheme: light dark } body { margin: 0; background: transparent }</style>
<div id="check"></div>
<script nonce="${nonce}">
const tell = message => parent.postMessage(message, ${JSON.stringify(page)}), broken = why => tell({ error: 'The check for people did not work (' + why + ')' })
tell({ here: true })
window.ready = () => turnstile.render('#check', { sitekey: ${JSON.stringify(env.TURNSTILE_SITEKEY)}, size: 'flexible', 'error-callback': code => { broken(code); return true }, callback: async token => {
  try { const r = await fetch('/new', { method: 'POST', body: token }); tell(r.ok ? { made: await r.json() } : { error: (await r.text()).trim() }) } catch { broken('no connection') }
} })
</script>
<script nonce="${nonce}" src="${turnstile}/turnstile/v0/api.js?onload=ready&render=explicit" async></script>
<script nonce="${nonce}">document.scripts[1].onerror = () => broken('it could not be loaded')</script>
`, { headers: { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store', 'Referrer-Policy': 'same-origin',
    'Content-Security-Policy': `default-src 'none'; script-src 'nonce-${nonce}' ${turnstile}; frame-src ${turnstile}; connect-src 'self'; style-src 'unsafe-inline'; frame-ancestors ${page}` } })
}
const TOKEN = 2048 // the longest answer Turnstile gives
async function isPerson(env, token, ip) {
  if (!token || token.length > TOKEN) return false
  try { return await askTurnstile(env, token, ip) } catch { return false }
}
async function askTurnstile(env, token, ip) {
  const r = await fetch('https://challenges.cloudflare.com/turnstile/v0/siteverify', { method: 'POST', body: new URLSearchParams({ secret: env.TURNSTILE_SECRET, response: token, remoteip: ip }) })
  return (await r.json()).success === true
}

// ----- Addresses -----
/** Whom the limits count as one. An IPv6 customer has a whole /64: the first four groups, once the zeros that :: leaves out are back */
function network(ip) {
  if (!ip.includes(':')) return ip
  const [head, tail] = ip.split('::').map(x => x.split(':').filter(Boolean))
  return (tail ? [...head, ...Array(Math.max(0, 8 - head.length - tail.length)).fill('0'), ...tail] : head).slice(0, 4).join(':')
}
export default {
  async fetch(request, env) {
    const url = new URL(request.url), origin = request.headers.get('Origin'), ip = request.headers.get('CF-Connecting-IP') ?? '', page = url.pathname.match(/^\/r\/([0-9a-f]{48})(\/page)?$/)
    const off = env.OFF ? 'The relay is switched off right now' : !env.TURNSTILE_SECRET && 'The relay has no TURNSTILE_SECRET yet'
    if (page?.[2]) {
      if (request.headers.get('Upgrade') !== 'websocket') return text(426, 'This address is for the rekodo page')
      // The browser does not show a page why its connection was refused, so accept it and close it with the reason
      const ticket = request.headers.get('Sec-WebSocket-Protocol')?.split(/,\s*/)[1] ?? ''
      if (off) return refuse(4004, off)
      if (!pages(env).includes(origin) || !same(ticket, await sign(env, `page ${page[1]}`)) || !await isRoom(env, page[1])) return refuse(4002, 'This room has ended')
      return env.ROOMS.getByName(page[1]).fetch(request)
    }
    if (off) return text(503, off)
    const size = Number(request.headers.get('Content-Length') ?? NaN)
    // One address cannot make or use many rooms at once
    const tooMany = async limiter => limiter && !(await limiter.limit({ key: network(ip) })).success && text(429, 'Too many requests from this address. Wait a minute', { 'Retry-After': '60' })
    if (url.pathname === '/new' && request.method === 'GET') { const to = url.searchParams.get('for'); return pages(env).includes(to) ? checkPage(env, to) : text(403, 'This page may not use the relay') }
    if (url.pathname === '/new' && request.method === 'POST') {
      if (origin !== url.origin) return text(403, 'This page may not use the relay')
      if (!(size <= TOKEN)) return text(413, 'This is not an answer from the check for people')
      return await tooMany(env.NEW_ROOMS) || (await isPerson(env, await request.text(), ip) ? Response.json(await newRoom(env), { headers: { 'Cache-Control': 'no-store' } }) : text(403, 'The check for people did not pass'))
    }
    if (page && request.method === 'POST') {
      const { messageMB } = limits(env)
      if (origin) return text(403, 'Web pages may not send to a room') // curl sends no Origin
      if (isNaN(size)) return text(411, 'Send the message with a Content-Length')
      if (size > messageMB * 1e6) return text(413, `The message is ${(size / 1e6).toFixed(1)} MB. The limit is ${messageMB} MB`)
      if (!await isRoom(env, page[1])) return text(410, 'This room has ended. Press Connect AI on the rekodo page for a new one')
      return await tooMany(env.MESSAGES) || env.ROOMS.getByName(page[1]).fetch(new Request(request.url, { method: 'POST', body: await request.arrayBuffer() })) // a slow sender keeps only this side busy, not the room
    }
    return text(404, 'This is the relay for Connect AI in rekodo. There is nothing to download here')
  },
}
function refuse(code, reason) {
  const [there, here] = Object.values(new WebSocketPair()); here.accept(); here.close(code, reason)
  return new Response(null, { status: 101, webSocket: there, headers: { 'Sec-WebSocket-Protocol': 'rekodo' } })
}

// ----- One room -----
// The page keeps a WebSocket open. The room sleeps while nothing happens, so anything it must remember is in storage.
// To the page: 8 bytes that number the question, then the message. Back: the same 8 bytes, then the answer
const NUMBER = 8
export class Room extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env); this.waiting = new Map(); this.limits = limits(env)
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair('ping', 'pong')) // answered without waking the room
    ctx.blockConcurrencyWhile(async () => { this.state = { seen: Date.now(), times: [], bytes: 0, waited: 0, end: 0, closed: false, ...await ctx.storage.get('state') } })
  }
  save() { this.ctx.storage.put('state', this.state) }
  /** When the page was last there. It sends a ping every 30 seconds, and the time of the last one is known without waking the room */
  seen() { const page = this.page(); return Math.max(this.state.seen, page ? this.ctx.getWebSocketAutoResponseTimestamp(page)?.getTime() ?? 0 : 0) }
  /** How long this room has waited for answers, in ms. Questions that wait at the same time count once */
  waited() { return this.state.waited + (this.waiting.size ? Date.now() - this.since : 0) }
  page() { return this.ctx.getWebSockets().find(x => x.readyState === WebSocket.OPEN) }
  fetch(request) { return request.headers.get('Upgrade') === 'websocket' ? this.open(endOf(new URL(request.url).pathname.split('/')[2])) : this.pass(request) }

  async open(end) {
    if (this.state.closed) return refuse(4002, 'This room has ended')
    const [there, here] = Object.values(new WebSocketPair())
    for (const old of this.ctx.getWebSockets()) this.drop(old, 4003, 'This room was opened in another tab')
    this.ctx.acceptWebSocket(here); this.state.end = end; this.state.seen = Date.now(); this.save(); await this.setAlarm()
    return new Response(null, { status: 101, webSocket: there, headers: { 'Sec-WebSocket-Protocol': 'rekodo' } })
  }
  async pass(request) {
    // The page can close or reload while the message comes in, so look at the room only when all of it is here. Nothing below waits before the send
    const body = new Uint8Array(await request.arrayBuffer())
    const now = Date.now(), { perMinute, totalMB, messageMB, answerSeconds, waitMinutes } = this.limits, { state } = this, page = this.page(); state.times = state.times.filter(t => t > now - MINUTE)
    if (state.closed) return text(410, 'This room has ended. Press Connect AI on the rekodo page for a new one')
    if (!page) return text(409, 'The rekodo page is not open. Open it again in the same tab, or press Connect AI for a new room')
    if (state.times.length >= perMinute) { const wait = Math.ceil((state.times[0] + MINUTE - now) / 1000); return text(429, `Too many messages. Wait ${wait} seconds`, { 'Retry-After': String(wait) }) }
    if (this.waited() >= waitMinutes * MINUTE) return text(410, `This room has waited ${waitMinutes} minutes for answers, which is the limit. Press Connect AI on the rekodo page for a new one`)
    state.times.push(now)
    if (body.length > messageMB * 1e6) return text(413, `The limit is ${messageMB} MB`)
    if (state.bytes + body.length > totalMB * 1e6) return text(413, `This room has passed its ${totalMB} MB. Press Connect AI on the rekodo page for a new one`)
    state.bytes += body.length; this.save()
    const message = new Uint8Array(NUMBER + body.length), number = crypto.getRandomValues(new Uint8Array(NUMBER)); message.set(number); message.set(body, NUMBER)
    const answer = await new Promise(ok => {
      const id = hex(number), timer = setTimeout(() => done(text(504, 'The page did not answer in time')), answerSeconds * 1000)
      const done = r => { clearTimeout(timer); const waited = this.waited(); if (this.waiting.delete(id) && !this.waiting.size) { state.waited = waited; this.save() } ok(r) }
      if (!this.waiting.size) this.since = now
      this.waiting.set(id, { page, done }); page.send(message)
    })
    return answer
  }
  webSocketMessage(page, data) {
    if (typeof data === 'string') return
    const question = this.waiting.get(hex(data.slice(0, NUMBER))), size = data.byteLength - NUMBER; if (question?.page !== page) return
    if (size > this.limits.messageMB * 1e6) return question.done(text(502, `The page's answer is over ${this.limits.messageMB} MB`))
    this.state.bytes += size; this.save()
    question.done(new Response(data.slice(NUMBER), { headers: { 'Content-Type': 'application/octet-stream', 'Cache-Control': 'no-store' } }))
  }
  /** Closes the page's side. Nobody will answer what it was asked */
  drop(page, code, reason) {
    try { page.close(code, reason) } catch {}
    for (const x of [...this.waiting.values()]) if (x.page === page) x.done(text(409, 'The rekodo page was closed before it answered'))
  }
  webSocketClose(page, code) {
    if (code === 4000) this.state.closed = true // Disconnect was pressed. The room stays shut, whoever still has its name
    this.left()
    this.drop(page, code === 1005 || code === 1006 ? 1000 : code, '')
  }
  webSocketError(page) { this.left(); this.drop(page, 1011, '') }
  /** The page is gone as of now. After the end of the room nothing may be stored any more */
  left() { const now = Date.now(); if (now < this.state.end) { this.state.seen = now; this.save() } }
  setAlarm() { const { end, closed } = this.state; return this.ctx.storage.setAlarm(closed ? end : Math.min(end, this.seen() + this.limits.awayMinutes * MINUTE)) }
  async alarm() {
    const { state, limits: { awayMinutes } } = this, now = Date.now(), all = (code, reason) => { for (const x of this.ctx.getWebSockets()) this.drop(x, code, reason) }
    // From its end on, the name alone is enough to turn everyone away, so nothing has to stay
    if (now >= state.end) { all(4002, 'This room has ended'); await this.ctx.storage.deleteAlarm(); return this.ctx.storage.deleteAll() }
    state.seen = this.seen(); const away = now >= state.seen + awayMinutes * MINUTE; state.closed ||= away; this.save()
    if (away) all(4001, `This page was away for ${awayMinutes} minutes`)
    await this.setAlarm()
  }
}
