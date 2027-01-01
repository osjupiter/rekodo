# What the relay can and cannot see

The relay passes messages between your AI and the rekodo page you have open. They are encrypted on both ends, and the relay does not have the key. This page says how that works, and what it does not protect against. You can check it in two short files: [`worker.js`](worker.js) is the relay, and [`../playground/connect.js`](../playground/connect.js) is the page's side and the script for the AI.

## Who knows what

| | Your page | Your AI | The relay |
|---|---|---|---|
| The key | makes it | gets it in the text you paste | never |
| The score, the commands and the answers | yes | yes | only encrypted |
| The room's name | yes | yes | yes |
| The room's ticket, which opens the page's side | yes | no | makes it, does not store it |
| IP addresses, times and sizes of messages | | | yes, while it handles them |

A room stores when its page was last there, when the messages of the last minute came, how many bytes went through, how long it waited for answers, when it ends, and whether it was closed. It stores no messages and no IP addresses, and all of it is deleted when the room ends. The Worker's own logs are turned off in `wrangler.toml`. The relay runs on Cloudflare, which handles the connections and runs the check for people (Turnstile).

## How messages are encrypted

- The page makes a random 256-bit key with `crypto.getRandomValues` for every room. Three keys come from it with SHA-256: one to encrypt, two to authenticate.
- Each message is encrypted with AES-256-CBC and a new random salt, in the format of `openssl enc -pbkdf2`. The usual 10,000 rounds of PBKDF2 are enough here, because the key is random and not a password somebody could guess.
- An authentication code, `SHA-256(out + SHA-256(in + message))`, covers the encrypted message. It is checked before anything is decrypted, so a changed message is refused.
- The code also covers the direction, the room, and for an answer the question it belongs to. So the relay cannot pass an answer off as a question, or as the answer to another one.
- To change the score, a message must name the version that the AI last received. So an old change cannot be played back later, and the AI cannot overwrite an edit you made in the meantime.

Why not AES-GCM: the script must run with nothing but `sh`, `curl` and `openssl`, and the `openssl enc` command does not offer it.

## Who may use it

- An AI gets nothing until you press Connect in the page.
- Room names are signed, so made-up ones are turned away. Only the page that made a room has its ticket.
- Browsers on other websites are refused, and only the addresses in `PAGES` may make rooms.
- Disconnect ends the room at once, and the pasted text no longer works. Otherwise it ends 30 minutes after the page was last there, and after 8 hours in any case.

## What this does not protect against

- **Anyone who has the pasted text.** It holds the key. After you have pressed Connect, whoever has it can read and change the score until the room ends. Someone who also recorded the encrypted messages could read those even later.
- **Your AI service.** It sees the score and the key, and may keep them in the history of the chat.
- **A changed page.** The encryption is done by the page, so you trust the site that serves it.
- **The relay refusing to work.** It can delay, drop or repeat messages. A repeated change is refused, as said above. A repeated question only gets an encrypted answer.
- **Sizes and times.** The relay can see that something was sent, when, and roughly how long it is.
