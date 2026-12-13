# Reaching XL from Claude on your own machine

Claude Desktop or Claude Code, on your Mac, can read and work in an XL
workspace through the Model Context Protocol (MCP): XL's binary speaks it over
standard input and output (`xlarge-server mcp`). This page sets up a demo workspace
on your machine and connects Claude to it. Spec 036.

Claude here is Anthropic's own application, used with your own account. XL
never holds a Claude subscription key and never uses one (Anthropic's terms,
code.claude.com/docs/en/legal-and-compliance): the product reaches a model only
through a model in the building or an API key (spec 033).

## 1. Start the demo workspace

In this repository, ask your coding agent to run, or run yourself:

```
just try-mcp
```

It keeps everything in `~/.xlarge-try`: a SurrealDB database on
`127.0.0.1:18017` that stays between runs, its password in a file, a copy of
the `xlarge-server` binary, and a workspace called `demo` with a day's work in it —
customers and a supplier, products, orders, invoices and their payments — made
as the public demo's front door makes one: a general small business in trade or
services (`xlarge-server admin demo-workspace`, spec 207's decisions; `--kind`
makes another kind). It prints where the settings for Claude are. Running it
again keeps the workspace as it is and gives a new token.

## 2. Connect Claude

**Claude Desktop.** Open **Settings → Developer → Edit Config**. Copy the
`xl-demo` entry from `~/.xlarge-try/claude_desktop_config.json` into the
`mcpServers` of the file that opens (or use the whole file, if you have no
other servers), save it, and quit and reopen Claude Desktop. `xl-demo` appears
among its connectors.

**Claude Code.** Run the line `just try-mcp` printed:

```
claude mcp add-json --scope user xl-demo "$(cat ~/.xlarge-try/claude-code.json)"
```

`claude mcp get xl-demo` says `Connected` when it works (checked with Claude
Code 2.1.273).

## 3. Ask it something

- "Müşterileri listele."
- "Hangi faturalar açık?"
- "Stoğu azalan ürünler hangileri?"
- "Draft a quote for the first customer."

Ask it to open a screen too: *"Müşterileri aç."* The answer is an A2UI 1.0
message and a link. A client that draws A2UI draws the screen; any other client
opens the link. A screen open reads and writes nothing.

Claude sees what the workspace's owner may see, and does what the owner may
do, through the same registry every button goes through: each tool says the
permission it needs, and one that asks to be confirmed says so. Every change it
makes is in the workspace's audit chain, in the owner's name and marked as an
agent's.

## 4. Stop, or remove it

`just try-mcp stop` stops the database; the workspace is kept for the next
`just try-mcp`. To remove it all, delete `~/.xlarge-try` and remove `xl-demo`
from Claude Desktop's settings (or `claude mcp remove --scope user xl-demo`).

## Good to know

- The token lasts thirty days; `just try-mcp` gives a new one.
- The database answers only this machine (`127.0.0.1`), and its password is in
  `~/.xlarge-try/db_password`, readable only by you.
- There are about five hundred action tools, one per action, plus
  `screen.open`, which draws a screen the person may see. Claude chooses among
  them by their descriptions.
- A workspace on a server is reached the same way, with a token from
  `xlarge-server admin user agent-token` and the server's database settings; reaching
  one over the internet, from claude.ai, is spec 036's remote MCP.
