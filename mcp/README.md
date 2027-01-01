# rekodo-mcp

A local [MCP](https://modelcontextprotocol.io) server that lets your AI read and change the score in the [rekodo page](https://osjupiter.github.io/rekodo/) you have open. It does the same as the script you can paste with Connect AI, but the AI needs no shell for it.

## Set it up once

You need [Node](https://nodejs.org) 20 or newer. Download [rekodo-mcp.mjs](https://raw.githubusercontent.com/osjupiter/rekodo/main/mcp/rekodo-mcp.mjs) and keep it somewhere. Then tell your AI app about it, with the full path to the file.

Claude Code:

```sh
claude mcp add --scope user rekodo -- node /path/to/rekodo-mcp.mjs
```

Apps with a JSON file for MCP servers, such as Claude Desktop or Cursor:

```json
{ "mcpServers": { "rekodo": { "command": "node", "args": ["/path/to/rekodo-mcp.mjs"] } } }
```

## Use it

1. Press Connect AI in the page, then Copy for MCP.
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
| `where` | What is playing, and which notes are selected |

- It is one file without any packages. It runs no commands, reads and writes no files, and only talks to the relay.
- The code holds the key to your page, and stays in the history of your chat. It stops working when you press Disconnect, 30 minutes after the page was last there, or after 8 hours.
- An edit never overwrites what you typed in the meantime. Ctrl + Z in the score takes back what the AI did.
- There is no warranty, as the [license](../LICENSE) says (AGPL-3.0-or-later).

`REKODO_RELAY` sets the address of another relay, to try things out: `http://localhost:8787`.
