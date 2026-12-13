---
status: accepted
date: 2026-10-07
---

# 0035 — A workspace as a connector for agents outside

Relates to: 0013 (what an agent may do), 0007 (how much a model is shown),
0010 (who is asking), 0011 (one door, one check, one chain), 0016 (no phone
home), 0026 (which workspace a request is for), 0033 (how the assistant reaches
a model). Spec 036, task 7.

Measured on MCP 2026-07-28 (the specification as published), Claude's connector
documentation as of 2026-10-07 (claude.com/docs/connectors/building and its
authentication page), and rmcp 3.5.1.

## Context

Spec 036 lets a person add their XL workspace to claude.ai as a custom
connector, and Claude then reads the workspace for them. The binary already
speaks MCP on standard input for an agent on the same machine (`xlarge-server mcp`).
What was left to decide is how an agent on the internet reaches a workspace,
how a person lets it in, what it may do once in, and what it is shown.

Claude's client, measured from its documentation: Streamable HTTP; OAuth by the
2025-03-26, 2025-06-18 and 2025-11-25 authorization specifications; a `401`
with `resource_metadata` starts the sign-in; it registers itself by Dynamic
Client Registration, or uses its Client ID Metadata Document only where the
authorization server advertises `client_id_metadata_document_supported` and
`none` among its token endpoint's methods; PKCE with S256 always; the hosted
apps come back to `https://claude.ai/api/mcp/auth_callback`, Claude Code to a
loopback address on any port; a token endpoint takes form-encoded bodies and
answers within ten seconds; a refresh token is rotated for a public client.

## Decision

**A workspace is its own authorization server and its own resource**, at its
own address (ADR 0026): `https://<workspace>.<domain>/mcp`. Its metadata says
so (RFC 9728 at `/.well-known/oauth-protected-resource[/mcp]`, RFC 8414 at
`/.well-known/oauth-authorization-server`), with the address the request
reached as the issuer. Sessions live in the workspace's database, so its
tokens can only be its own.

**A program registers itself and holds no secret** (RFC 7591): it is given an
id, and proves itself with PKCE (S256) at every code. **A Client ID Metadata
Document is not accepted**: it would have the server fetch an address a
stranger names, which the egress rule of ADR 0016 refuses, and Claude falls
back to registering itself where it is not advertised. A workspace keeps at
most 200 programs waiting for anybody's consent; one nobody consented to
within a day is cleared by the server's sweeper with the old requests, codes
and refresh tokens, never by a request (ADR 0014).

**A person agrees on the product's own screen, signed in with the product's
own sign-in**, its second step included. `/oauth/authorize` checks what was
asked — a code, a registered address (a loopback one on any port, RFC 8252),
an S256 challenge, this resource — keeps it for ten minutes, and sends the
browser to `/#connect=<id>`, where the client takes it out of the address and
opens the consent screen after signing in. The screen names the program as it
named itself, the host it sends the person back to, a warning when that is
only this machine, and how much the agent is shown. Agreeing sends the browser
back with a code (a minute, spent once) and the issuer (RFC 9207); refusing,
with `access_denied`. Both are a person's acts in the chain; the address with
the code in it is kept there as `[redacted]`.

**What the agent may do is the person's lendings (ADR 0013), and a scope is
the name of one** (spec 211 §2, 2026-11-29; it replaced "not a scope"). Both
metadata documents list `scopes_supported`: `xl.read`, which lends
`agents.reading`, and one `xl.write.<module>` per module with writes to lend,
which lends `<module>.agent_writes` (every write of the module a person makes,
made when the registry is; 120 calls an hour, thirty days). A program asks
with `scope` at `/oauth/authorize`; asking for none is `xl.read`, and a scope
this workspace does not offer is refused with `invalid_scope`. The consent
screen offers reading ticked and each module asked for unticked, so the person
may grant less than was asked and never more; the token response's `scope`
names what was granted. Reading, `agents.reading`, is every
read of the build that a person makes, made when the registry is, so a
module's new read is in it — and nothing that writes. It leaves out the
machinery of trust (lendings and models, keys, hooks, the chain, erasure,
signing in, a ticket to listen with), a person's conversations with the team,
and asking the workspace's own model. Six hundred calls an hour, thirty days.
The agent is offered as tools only what one of its lendings names, its
person's role allows, the workspace has and does not wait on the person's own
word; it is refused the rest with `agent.not_lent` at the registry, where
every other check is, and a write it was not lent even where anybody may make
it. The role check runs after the lending's, so a scope never widens a role.
Each call spends the lending whose set names it, and the chain names that one.

**A connector is one person's consent to one program, under its lendings**:
one for each scope granted, each with its own rate and end. A connector agreed
before scopes holds its one lending and reads as `xl.read`. Its
access token is an agent's session for the person that names it, an hour long;
its refresh token is spent at its first use and hands out the next, thirty
days unused. Each "once" — a request answered, a code spent, a refresh token
spent — is one statement that writes the record it is about and says whether
it did (ADR 0014). Ending a connector ends its access tokens at once and its
refresh tokens with them; the lendings stay the person's to take back.

**Two rates hold a connector** (spec 211 §7, 2026-11-29). Each lending's own,
so many calls an hour, counted in the workspace and refused with
`agent.over_rate` as a tool error. And a burst at `/mcp`, ten calls a second
per access token, asked before anything is read from a database (the
workspace's record, the bearer, the switch): the eleventh call inside a second
is answered `429` with `Retry-After` in whole seconds and a JSON-RPC error
`-32029` whose data is `connector.too_many_calls`. Before the lookup no
connector is known, so the burst is counted by the bearer's digest, never the
token, in memory and bounded to ten thousand bearers (`connector_burst.rs`).
The log line names the tenant and nothing of the token. Nothing for the
operator to set.

**A connector's token is accepted at `/mcp` and nowhere else, and `/mcp`
accepts nothing else.** A person's session or a key is no connector's token;
a connector's token is refused at every other door. A request from a page
whose `Origin` is neither the workspace nor Claude's is refused.

**What the agent is shown is the owner's choice**: masked by default — every
field a read policy guards and every field an action calls personal arrive as
`[masked]`, whoever they are about — or whole. A secret reaches no agent at
either.

**Every call is in the chain**, naming the person, that an agent acted, the
lending and the connector. The connector is a field of the entry in its hash
only when present, so every entry before hashes as it did. A read by a
connector is in the chain too — which read, asked how, and how many records,
never what they said — because what it is shown leaves the workspace.

**Streamable HTTP without sessions or streams.** Every message is a POST
answered with one JSON object; `GET` and `DELETE` are `405`. The server speaks
2026-07-28, whose headers (`MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name`)
must say what the body says, and 2025-06-18, whose handshake Claude's client
uses, answered in that revision's shape. A method it does not do is a `404` in
the newer revision and a `200` with the error in the older.

**Two switches, both closed until opened.** The server's (`XLARGE_CONNECTOR`):
the demo opens it; the hosted service keeps it closed until the lawyer's word
(A28), as cloud models wait for A25. The workspace owner's: a demo laboratory
is made with it open.

**No SDK.** Measured on rmcp 3.5.1: eight releases in the ten weeks since
3.0.0, with breaking changes among them; its OAuth half is a client and
offers no authorization server, so the half that is most of this work would
be ours anyway; its HTTP server brings a session layer the 2026-07-28 revision
removed. The protocol is one page of `mcp.rs`, shared by both ways in.

## Consequences

**Easier.** A person reaches their workspace from Claude without a key ever
being typed, copied or kept by anybody; the owner closes the door in one act
and a person ends their connector in another; what an agent did is read in the
chain beside what the person did.

**Harder.** Registrations by strangers are rows in a workspace: bounded and
swept, but rows. An agent that reads a long list pays in calls of its hour.
Claude's client moving to the newer revision, or to Client ID Metadata
Documents only, is a change here; `mcp.rs` and `connector.rs` are where.

**Watch for.** The reading set growing into something a person would not
lend: it is every read, by design, so a new read that shows something no agent
should see must be added to what it leaves out. A test lists the set and
refuses a write in it.
