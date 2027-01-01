# rekodo-mcp

A local [MCP](https://modelcontextprotocol.io) server that lets your AI read and change the score in the [rekodo page](https://osjupiter.github.io/rekodo/) you have open. It does the same as the script you can paste with Connect AI, but the AI needs no shell for it.

## Set it up once

The quickest way is to paste the text from the page to your AI. It runs `npx -y github:osjupiter/rekodo setup`, which prints these steps and changes nothing, and then adds the server. By hand:

You need [Node](https://nodejs.org) 20 or newer and [git](https://git-scm.com). There is nothing to download by hand: `npx` gets the server from this repository.

Claude Code:

```sh
claude mcp add --scope user rekodo -- npx -y github:osjupiter/rekodo
```

Codex:

```sh
codex mcp add rekodo -- npx -y github:osjupiter/rekodo
```

Apps with a JSON file for MCP servers, such as Claude Desktop or Cursor:

```json
{ "mcpServers": { "rekodo": { "command": "npx", "args": ["-y", "github:osjupiter/rekodo"] } } }
```

Use `npx` as it is on Windows too. If an app there cannot start it, use `cmd` as the command and put `/c` and `npx` before the rest, in its JSON file. Typed into Git Bash, `/c` turns into a path.

This starts the newest version in the main branch. To stay with one you have looked at, add its commit: `github:osjupiter/rekodo#<commit>`. Or download [rekodo-mcp.mjs](rekodo-mcp.mjs), which is all of it, and use `node` with the full path to the file.

## Use it

1. Press Connect AI in the page, choose For Claude Code / Codex, and press Copy.
2. Paste that to your AI.
3. Press Connect in the page.

Then ask for what you want to hear. You can also select notes in the page and say "make these lower".

## What it does

| Tool | |
|---|---|
| `connect` | Connects to the page with the code |
| `get_score` | Reads the score |
| `edit_score` | Changes parts of it |
| `replace_score` | Replaces all of it |
| `new_song` | Adds a new song |
| `seek`, `loop` | Plays from a bar, or repeats some bars |
| `analyze` | Loudness, peaks, balance and width of the song, its parts and each sound |
| `list_songs`, `open_song` | Goes to another song |
| `doc` | What to read about writing for rekodo, such as the guide to sounds |
| `where` | What is playing, and which notes are selected |

- It is one file without any packages. It runs no commands, reads and writes no files, and only talks to the relay.
- The code holds the key to your page, and stays in the history of your chat. It stops working when you press Disconnect, 30 minutes after the page was last there, or after 8 hours.
- An edit never overwrites what you typed in the meantime. Ctrl + Z in the score takes back what the AI did.
- There is no warranty, as the [license](../LICENSE) says (AGPL-3.0-or-later).

To remove it: `claude mcp remove --scope user rekodo`, or `codex mcp remove rekodo`. In other apps, take it out of the JSON file.

`REKODO_RELAY` sets the address of another relay, to try things out: `http://localhost:8787`.
