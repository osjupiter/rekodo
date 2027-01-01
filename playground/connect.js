// Connect AI: an AI that has only sh, curl and openssl reads the score in this page, sends a changed one, and gets the result back.
// A relay (relay/worker.js) passes the messages on. They are encrypted with a key that is made here, and only the pasted text carries it
// Only these two pages may use it, so a copy of the playground somewhere else has no button
const RELAY = ['localhost', '127.0.0.1'].includes(location.hostname) ? `http://${location.hostname}:8787` : location.origin === 'https://osjupiter.github.io' ? 'https://rekodo-relay.osjupiter.workers.dev' : ''
const $ = id => document.getElementById(id), KEPT = 'connect-ai', PATIENCE = 75e3 // answer before the relay gives up at 90 s

// ----- Encryption -----
// Everything here has to be possible with the openssl command as well, from LibreSSL on a Mac to the one in Git for Windows. It has no AES-GCM,
// so messages are AES-256-CBC with an authentication code over the result. The code is built like HMAC: hash(out + hash(in + message)), where `in` and `out` are
// independent keys that fill one 64-byte block of SHA-256 each. `openssl dgst -hmac` would show the key to every process on the machine
const utf8 = s => new TextEncoder().encode(s), hex = b => Array.from(new Uint8Array(b), x => x.toString(16).padStart(2, '0')).join(''), random = n => hex(crypto.getRandomValues(new Uint8Array(n)))
const join = (...parts) => { const l = parts.map(x => typeof x === 'string' ? utf8(x) : new Uint8Array(x)), o = new Uint8Array(l.reduce((a, x) => a + x.length, 0)); let at = 0; for (const x of l) { o.set(x, at); at += x.length } return o }
const hash = b => crypto.subtle.digest('SHA-256', b), MARK = 64, SALTED = 'Salted__'
async function cipher(key) {
  const part = async name => hex(await hash(utf8(key + name))), [within, out, password] = await Promise.all(['in', 'out', 'enc'].map(part)), base = await crypto.subtle.importKey('raw', utf8(password), 'PBKDF2', false, ['deriveBits'])
  // The same as openssl enc -aes-256-cbc -md sha256 -pbkdf2 -iter 10000
  const aes = async (salt, use) => { const b = await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: 10000 }, base, 384); return [{ name: 'AES-CBC', iv: b.slice(32) }, await crypto.subtle.importKey('raw', b.slice(0, 32), 'AES-CBC', false, [use])] }
  // `about` says which way a message goes, in which room and to which question, so one cannot be passed off as another
  const mark = async (about, box) => hex(await hash(join(out, await hash(join(within, about, box)))))
  return {
    async lock(about, text) { const salt = crypto.getRandomValues(new Uint8Array(8)), box = join(SALTED, salt, await crypto.subtle.encrypt(...await aes(salt, 'encrypt'), utf8(text))); return join(await mark(about, box), box) },
    /** Returns [text, mark], or null if this was not made with the key */
    async unlock(about, message) {
      const given = new TextDecoder().decode(message.subarray(0, MARK)), box = message.subarray(MARK); if (await mark(about, box) !== given) return null
      return [new TextDecoder().decode(await crypto.subtle.decrypt(...await aes(box.slice(8, 16), 'decrypt'), box.slice(16))), given]
    },
  }
}

// What the AI can read about sounds. Through the page, because many AIs can reach nothing but the relay
const DOCS = { 'samples.md': 'How to choose sounds: instruments and drum kits by name, with code to paste and their licenses', 'sound-index.md': 'Every sound name there is', 'mixing.md': 'How to balance a song when you cannot hear it: what the numbers of analyze mean, and what to do when it is buried, muddy, harsh or flat' }

// ----- The text to paste -----
const script = ({ relay, room, key }) => `#!/bin/sh
# Talks to an open rekodo page. The relay in between only sees encrypted data. This file holds the key
ROOM=${room}
KEY=${key}
RELAY=${relay}
set -u; umask 077; LC_ALL=C; export LC_ALL
case "\${1-} $#" in 'get 2'|'full 2'|'put 2'|'new 2'|'where 1'|'doc 1'|'doc 2'|'seek 2'|'loop 1'|'loop 3'|'list 1'|'open 2'|'analyze 1'|'analyze 3') ;; *) echo 'Usage: sh rekodo.sh get|full|put|new song.js, or: sh rekodo.sh where | seek BAR | loop [FIRST LAST] | analyze [FIRST LAST] | list | open SONG | doc [NAME]'; exit 2;; esac
here=$(cd "$(dirname "$0")" && pwd) && t=$(mktemp -d) || exit 1; trap 'rm -rf "$t"' EXIT
part() { printf %s "$KEY$1" | openssl dgst -sha256 -r | cut -c1-64; }
IN=$(part in); OUT=$(part out); ENC=$(part enc); export ENC
mark() { { printf %s "$IN$1"; cat "$2"; } | openssl dgst -sha256 -binary | { printf %s "$OUT"; cat; } | openssl dgst -sha256 -r | cut -c1-64; }
aes() { openssl enc -aes-256-cbc -md sha256 -pbkdf2 -iter 10000 -pass env:ENC "$@"; }
case $1 in put|new) { echo "$1 $(cat "$here/version" 2>/dev/null)"; cat "$2"; } > "$t/ask" || exit 1;; doc) echo "doc$([ $# = 1 ] || echo " $(basename "$2")")" > "$t/ask";; *) echo "$*" > "$t/ask";; esac
aes -in "$t/ask" -out "$t/box" || exit 1; m=$(mark "ask$ROOM" "$t/box")
code=$({ printf %s "$m"; cat "$t/box"; } | curl -sS -m 100 -o "$t/back" -w '%{http_code}' -H 'Content-Type: application/octet-stream' --data-binary @- "$RELAY/r/$ROOM") || { echo "Could not reach the relay. In a sandbox, network access to $RELAY has to be allowed"; exit 1; }
[ "$code" = 200 ] || { echo "The relay answered $code: $(head -c 300 "$t/back")"; exit 1; }
tail -c +65 "$t/back" > "$t/box"; [ "$(head -c 64 "$t/back")" = "$(mark "say$ROOM$m" "$t/box")" ] || { echo 'The page could not read this, or the answer is not from the page. This script may belong to an older room'; exit 1; }
aes -d -in "$t/box" -out "$t/say" || exit 1
sed '/^$/q' "$t/say" > "$t/head"; sed -n 's/^version //p' "$t/head" > "$here/version"; sed '/^version /d; /^$/d' "$t/head"
grep -q '^ok' "$t/head" || exit 1
case "$1 $#" in 'get 2'|'full 2'|'doc 2') sed '1,/^$/d' "$t/say" > "$2" && echo "Wrote $2";; esac
`
const pasteText = link => `You can read and change the Strudel score that is open in my rekodo page, and I hear it right away.

1. Save the script at the end as rekodo.sh in a new temporary folder, not in a repository. It holds the key to my page, so don't commit it or send it anywhere.
2. sh rekodo.sh get song.js
   Writes the current score to song.js and tells you what is playing.
3. Change song.js, then: sh rekodo.sh put song.js
   The page plays it. You get "ok", or "error" with the line number. Fix errors and put again.
   A long song goes on rendering after that. where says whether it is done or stopped with an error.
4. sh rekodo.sh where
   Tells you what is playing and which notes I have selected, with their bars, sounds and pitches. Run it when I say something like "here" or "these notes". get says it too.
5. sh rekodo.sh new song.js
   Adds song.js as a new song and plays it, instead of changing the open one. A line like // @title My song names it.
6. sh rekodo.sh seek 13
   Plays from bar 13. sh rekodo.sh loop 13 20 repeats bars 13 to 20, and sh rekodo.sh loop without numbers ends that. After a change, go to the bars you changed, so that I hear them right away.
7. sh rekodo.sh list
   Lists my songs with numbers. sh rekodo.sh open 3 opens one by its number or name. Get it before you change it.
8. sh rekodo.sh analyze
   Measures the whole song, or some bars with sh rekodo.sh analyze 13 20, because you cannot hear it. Gives JSON: lufs (loudness), peak (dB, clips above 0), low, mid and high (percent of the loudness, split at 250 and 4000 Hz) and width (0 mono, 0.5 very wide, above that the sides cancel out in mono), for the song, its parts and each sound alone. sh rekodo.sh doc mixing.md says what to make of it. Use it before you call a song done, and when I say that something is too quiet, buried, harsh or flat.
9. sh rekodo.sh doc
   Lists what you can read about writing for rekodo. With a name from the list, as in sh rekodo.sh doc samples.md, it writes that one to a file here.
   Read samples.md before you write a new song or choose an instrument. Plain waveforms such as sawtooth sound thin where a real instrument is meant.

- The first time, the page asks me whether you may connect. Before your first command, tell me to press Connect there. The command waits for that.
- Something like ⟦mp3 11 KB #3⟧ in the score is a recording that stays in the page. Keep it as it is. "full" instead of "get" writes the recordings out as text, which can be very long.
- If put says that the score has changed, I edited it. Get it again under another name and make your change in that one.
- It needs sh, curl and openssl. On Windows, run it with Git Bash, which has all three.
- It works while my page is open, until ${new Date(link.end).toLocaleTimeString('en', { hour: '2-digit', minute: '2-digit', timeZoneName: 'short' })} at the latest. At most ${link.perMinute} messages a minute, and ${link.messageMB} MB each.

\`\`\`sh
${script(link)}\`\`\`
`

// For the MCP server in mcp/, which does what the script does. An AI that does not have it yet can add it with this text
const codeText = ({ room, key }) => `Connect to my rekodo page with the code rekodo:${room}:${key}
If you have no rekodo tools yet, run \`npx -y github:osjupiter/rekodo setup\` and follow what it prints.`

/** page: { title, text, score, put(text), add(text), missing(text), render(), rendering(), go(first, last), analyze(first, last), unloop(), songs(), open(id), where(), selection(), changed() }. render() waits until the song is done, or plays and takes longer, and returns { error } or { done } */
export function connectAI(page) {
  if (!RELAY) return
  let link = null, code, socket = null, alive = 0, tries = 0, retry, known = null, permission = null, note = '', checking = null, again = false
  $('ai').hidden = false
  const keep = () => { try { link ? sessionStorage.setItem(KEPT, JSON.stringify(link)) : sessionStorage.removeItem(KEPT) } catch {} }

  // ----- The panel -----
  const show = open => { again = false; $('ai-panel').hidden = !open; $('ai-button').setAttribute('aria-expanded', open) }
  function draw() {
    // Once an AI is connected, its text is of no more use, so examples of what to say take its place. Another chat can still get the text
    const asking = !!permission, on = socket?.readyState === 1, tips = !!link?.allowed && !again
    $('ai-tips').hidden = asking || !tips; $('ai-foot').hidden = !link || asking; $('ai-copy').hidden = tips; $('ai-again').hidden = !tips
    $('ai-check').hidden = !checking; $('ai-ask').hidden = !asking; $('ai-note').hidden = asking; $('ai-link').hidden = !link || asking || tips; $('ai-start').hidden = !!link || !!checking
    const [before, after] = asking ? ['', ' wants to connect'] : link?.allowed && on ? ['', ' connected'] : ['Connect ', ''], words = x => { const e = document.createElement('span'); e.textContent = x; return e }
    $('ai-button').replaceChildren(words(before), 'AI', words(after)); $('ai-button').setAttribute('aria-label', `${before}AI${after}`); $('ai-button').classList.toggle('asks', asking); $('ai-button').classList.toggle('on', !asking && !!link?.allowed && on) // a narrow bar shows only "AI"
    $('ai-note').textContent = link && !on ? 'Connecting to the relay' : !again && note || (checking ? 'Checking that you are a person' : !link ? 'Your AI can read and change the score in this page. It needs no account.' : tips ? 'Connected. Waiting for the AI' : 'Copy this text and paste it to your AI. Whoever has it can use this page until you disconnect.'); page.changed()
  }
  const tell = text => { note = text; draw() }
  $('ai-button').onclick = () => { show($('ai-panel').hidden); if (!$('ai-panel').hidden && !link && !checking && !note) begin(); else draw() }
  $('ai-start').onclick = begin
  $('ai-again').onclick = () => { again = true; draw(); $('ai-copy').focus() }
  // A click on an example copies it
  for (const b of $('ai-tips').querySelectorAll('li button')) { const text = b.textContent; b.onclick = async () => { try { await navigator.clipboard.writeText(text); b.textContent = 'Copied. Paste it to your AI' } catch { return } setTimeout(() => { b.textContent = text }, 1500) } }
  // A click outside or Escape closes the panel, but not while it waits for an answer
  const leave = () => { if ($('ai-panel').hidden || checking || permission) return false; show(false); return true }
  document.addEventListener('pointerdown', e => { if (!e.target.closest('#ai')) leave() })
  $('ai').addEventListener('keydown', e => { if (e.key === 'Escape' && leave()) $('ai-button').focus() })
  // Two texts to choose from. The choice is kept for the next time
  const KINDS = { agent: pasteText, mcp: codeText }; let kind = 'agent'; try { if (Object.hasOwn(KINDS, localStorage.getItem(KEPT))) kind = localStorage.getItem(KEPT) } catch {}
  function showText() { for (const b of $('ai-kinds').children) { const on = b.dataset.kind === kind; b.setAttribute('aria-pressed', on); $(`ai-${b.dataset.kind}`).hidden = !on } $('ai-text').value = link ? KINDS[kind](link) : ''; $('ai-text').scrollTop = 0 }
  $('ai-kinds').onclick = e => { const k = e.target.dataset.kind; if (k) { kind = k; try { localStorage.setItem(KEPT, k) } catch {} showText() } }
  $('ai-copy').onclick = async () => { try { await navigator.clipboard.writeText($('ai-text').value); $('ai-copy').textContent = 'Copied' } catch { $('ai-text').focus(); $('ai-text').select(); $('ai-copy').textContent = 'Press Ctrl + C' } setTimeout(() => { $('ai-copy').textContent = 'Copy' }, 2000) }
  $('ai-cut').onclick = () => { socket?.close(4000); end('Disconnected. The text you pasted no longer works.') }
  $('ai-yes').onclick = () => { link.allowed = true; keep(); permission?.ok(true); permission = null; tell(''); $('ai-button').focus() } // the panel stays open and shows the examples
  $('ai-no').onclick = () => { permission?.ok(false); permission = null; tell('Refused'); setTimeout(() => { socket?.close(4000); end('Refused. The text you pasted no longer works.') }, 300) } // let the answer out first

  // ----- A new room -----
  function begin() {
    note = ''; const frame = checking = document.createElement('iframe'); frame.title = 'Check that you are a person'; frame.src = `${RELAY}/new?for=${encodeURIComponent(location.origin)}`; $('ai-check').replaceChildren(frame); draw()
    const stop = text => { removeEventListener('message', hear); $('ai-check').replaceChildren(); checking = null; tell(text) }
    const hear = ({ source, origin, data }) => {
      if (source !== frame.contentWindow || origin !== RELAY) return
      if (data.here) { frame.here = true; return }
      if (!data.made) return stop(data.error)
      link = { ...data.made, relay: RELAY, key: random(32), allowed: false }; stop(''); start()
    }
    addEventListener('message', hear) // a frame that could not be loaded says nothing
    setTimeout(() => { if (checking === frame && !frame.here) stop('Could not reach the relay') }, 15e3)
  }
  async function start() { keep(); code = await cipher(link.key); showText(); draw(); open() }
  /** Forgets the key, so that nothing sent to this room can be read any more */
  function end(why) { clearTimeout(retry); link = code = known = null; socket = null; again = false; permission?.ok(false); permission = null; keep(); showText(); tell(why) }

  // ----- The connection -----
  function open() {
    clearTimeout(retry); if (!link) return
    const s = socket = new WebSocket(`${RELAY.replace(/^http/, 'ws')}/r/${link.room}/page`, ['rekodo', link.ticket]); s.binaryType = 'arraybuffer'
    s.onopen = () => { alive = Date.now(); tries = 0; draw() }
    s.onmessage = ({ data }) => { alive = Date.now(); if (typeof data !== 'string') answer(s, new Uint8Array(data)) }
    s.onclose = e => {
      if (socket !== s) return
      // The relay says why it closed the room for good. Anything else is a lost connection
      if (e.code >= 4000) return end(`${e.reason || 'The connection was closed'}. Press the button for a new room.`)
      draw(); retry = setTimeout(open, Math.min(30e3, 1000 * 2 ** tries++))
    }
  }
  // A dead connection can look open for minutes, so ask now and then. This also keeps routers from dropping it
  setInterval(() => { if (socket?.readyState !== 1) return; if (Date.now() - alive > 150e3) { const s = socket; socket = null; s.close(); return open() } socket.send('ping') }, 30e3)
  addEventListener('online', () => { if (link && socket?.readyState !== 1) open() })

  // ----- Messages from the AI -----
  // A version stands for the score as the AI last saw it. A put needs the newest one, so it cannot write over an edit made here, and a recorded put cannot be played back
  const version = () => { known = { version: random(8), text: page.text }; return `version ${known.version}` }
  const now = () => [`Song: ${page.title}`, page.where(), ...[page.rendering()].filter(Boolean), page.selection() || 'No notes are selected']
  const late = (promise, value) => new Promise(ok => { const t = setTimeout(ok, PATIENCE, value); promise.then(x => { clearTimeout(t); ok(x) }) })
  const allowed = () => { if (link.allowed) return true; if (!permission) { permission = {}; permission.answer = new Promise(ok => { permission.ok = ok }); show(true); tell('') } return permission.answer }
  // The relay refuses more than this in a minute, and says so, but then it is too late to plan
  let came = []; const messages = () => { came = came.filter(t => t > Date.now() - 60e3); return Math.max(0, (link?.perMinute ?? 0) - came.length) }
  async function answer(s, data) {
    const { room, messageMB } = link, { lock, unlock } = code, opened = await unlock(`ask${room}`, data.subarray(8)).catch(() => null)
    const reply = async (mark, lines, score) => { const left = messages(), text = [...lines, ...left <= 5 ? [`${left} more messages this minute`] : [], '', score ?? ''].join('\n'), box = await lock(`say${room}${mark}`, text); if (s.readyState === 1) s.send(join(data.subarray(0, 8), box)) }
    came.push(Date.now())
    // Without the key there is nothing to say, not even that it was wrong. The script notices that the mark does not fit
    if (!link) return
    if (!opened) { if (s.readyState === 1) s.send(data.slice(0, 8)); return }
    const [message, mark] = opened, at = message.indexOf('\n'), line = message.slice(0, at), [command, given, last] = line.split(' '), score = message.slice(at + 1).replace(/\r\n?/g, '\n')
    const yes = await late(Promise.resolve(allowed()), null)
    if (yes === null) return reply(mark, ['error', 'Nobody has pressed Connect on the page yet. Ask for it, then run this again'])
    if (!yes) return reply(mark, ['error', 'The person at the page refused the connection'])
    const time = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
    if (command === 'get' || command === 'full') {
      const text = command === 'full' ? page.score : page.text, size = utf8(text).length; if (size > messageMB * 1e6 - 1000) return reply(mark, ['error', `The score is ${(size / 1e6).toFixed(1)} MB, over the limit of ${messageMB} MB. ${command === 'full' ? 'Use get, which leaves the recordings out' : ''}`])
      tell(`Connected. The AI read the score at ${time}`); return reply(mark, ['ok', version(), ...now()], text)
    }
    // No new version here: the AI has not seen the score again, so an edit made since must still stop its next put
    const same = known?.text === page.text ? `version ${known.version}` : 'The score has changed since you last read it'
    if (command === 'where') return reply(mark, ['ok', same, ...now()])
    if (command === 'seek' || command === 'loop') {
      const isBar = x => /^[1-9]\d{0,4}$/.test(x), loops = command === 'loop'
      if (loops && !given) { page.unloop(); return reply(mark, ['ok', same, page.where()]) }
      if (!isBar(given) || loops && (!isBar(last) || +last < +given)) return reply(mark, ['error', same, loops ? 'Give the first and the last bar, as in loop 13 20' : 'Give a bar, as in seek 13'])
      const wrong = await late(page.go(+given, loops ? +last : undefined), 'It is still rendering that part'); return reply(mark, [wrong ? 'error' : 'ok', same, wrong || page.where()])
    }
    if (command === 'analyze') {
      const n = [given, last].filter(x => x !== undefined); if (n.some(x => !/^[1-9]\d{0,4}$/.test(x)) || n.length === 1 || +last < +given) return reply(mark, ['error', same, 'Give the first and the last bar, as in analyze 13 20, or nothing for the whole song'])
      const r = await late(page.analyze(...n.map(Number)), { error: 'Still measuring. Run this again in a moment' }); return reply(mark, r.error ? ['error', same, r.error] : ['ok', same, r])
    }
    if (command === 'list') return reply(mark, ['ok', same, ...page.songs().map((x, i) => `${i + 1}. ${x.name}${x.open ? ' (open now)' : ''}`)])
    if (command === 'open') {
      const name = line.slice(5).trim(), songs = page.songs(), found = /^\d+$/.test(name) && songs[name - 1] ? [songs[name - 1]] : songs.filter(x => x.name === name)
      if (found.length !== 1) return reply(mark, ['error', same, found.length ? `There are ${found.length} songs called ${name}. Use the number from list` : `There is no song ${name}. list has them all`])
      if (!found[0].open) { known = null; await page.open(found[0].id) }
      tell(`Connected. The AI opened “${page.title}” at ${time}`); return reply(mark, ['ok', found[0].open ? same : '', `Opened ${page.title}. Get it before you change it`, page.where()].filter(Boolean))
    }
    if (command === 'doc') {
      const list = Object.entries(DOCS).map(([name, about]) => `${name}: ${about}`)
      if (!given) return reply(mark, ['ok', same, ...list])
      if (!Object.hasOwn(DOCS, given)) return reply(mark, ['error', same, `There is no ${given}. There are:`, ...list])
      const text = await fetch(`https://raw.githubusercontent.com/osjupiter/rekodo/main/docs/${given}`, { signal: AbortSignal.timeout(20e3) }).then(r => r.ok ? r.text() : null).catch(() => null)
      return text === null ? reply(mark, ['error', same, `Could not load ${given}. Try again in a moment`]) : reply(mark, ['ok', same], text)
    }
    if (command !== 'put' && command !== 'new') return reply(mark, ['error', `There is no command ${command}`])
    if (!score.trim()) return reply(mark, ['error', 'The score is empty'])
    if (command === 'new' && given !== known?.version) return reply(mark, ['error', 'Run get once more first, then new'])
    if (command === 'put' && (!known || given !== known.version || page.text !== known.text)) return reply(mark, ['error', 'The score in the page has changed since you last read it, or you have not read it yet. Get it again and make your change in that one'])
    const gone = page.missing(score); if (gone) return reply(mark, ['error', version(), gone])
    known = null; if (command === 'new') await page.add(score); else page.put(score); const sent = page.text
    tell(command === 'new' ? `Connected. The AI added “${page.title}” at ${time}` : `Connected. The AI changed the score at ${time}. Ctrl + Z in the score takes it back`)
    const r = await late(page.render(), { done: 'It is still rendering. No errors so far' })
    if (page.text !== sent) return reply(mark, ['ok', 'The person changed the score again before this was done, so get it again'])
    return reply(mark, [r.error ? 'error' : 'ok', version(), r.error ?? r.done, `${r.error ? 'What the page had before goes on. ' : ''}${page.where()}`])
  }

  // Back after a reload
  try { link = JSON.parse(sessionStorage.getItem(KEPT)) } catch {}
  if (link?.relay === RELAY && link.end > Date.now()) start(); else { link = null; keep(); draw() }
  return { get connected() { return !!link?.allowed && socket?.readyState === 1 } }
}
editor.js