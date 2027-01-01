# rekodo-relay

The relay behind Connect AI. It passes encrypted messages on and cannot read them: [SECURITY.md](SECURITY.md) says how, and what that does not protect against.

To run your own, you need a Cloudflare account and Node.

1. In the Cloudflare dashboard, make a Turnstile widget. Its hostname is the address of the relay (`rekodo-relay.<your subdomain>.workers.dev`), not the one of the rekodo page, because the check runs in a frame of the relay's own.
2. Put its site key in `wrangler.toml`, as `TURNSTILE_SITEKEY`.
3. `npm install`, then `npx wrangler login`.
4. `npx wrangler secret put TURNSTILE_SECRET` and paste the secret key when it asks. Never put it in a file here. If it says that the Worker does not exist yet, let it make one.
5. `npm run deploy`. It prints the address of the relay.
6. Put that address in `RELAY` in `playground/connect.js`, without a slash at the end. Until then the public page does not show the button.

To switch it off in a hurry, put any text in `OFF` in `wrangler.toml` and deploy again.
Changing `TURNSTILE_SECRET` ends every open room, because it also signs their names.

## Try it on this computer

Put this in `relay/.dev.vars`, which git ignores. These are Cloudflare's keys for testing, and everyone passes.

```
TURNSTILE_SITEKEY=1x00000000000000000000AA
TURNSTILE_SECRET=1x0000000000000000000000000000000AA
PAGES=http://localhost:8000
```

Then run `npm run dev` here and `python3 -m http.server -d playground` in the root of the repository, and open http://localhost:8000. On localhost the page uses the relay on port 8787.
