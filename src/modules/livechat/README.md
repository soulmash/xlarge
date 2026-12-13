# Live chat

A visitor on the workspace's site opens a chat. The conversation is a group
channel (the talk screen), so an operator answers with the screen they already
use. The visitor holds a token in `X-Livechat-Token`; only its digest is stored.
A conversation is open, offline (nobody was on and the visitor left a message),
or closed. Closing is final: a visitor who writes again starts a new conversation.

- **Company wall:** settings, conversations, rules, tags, expertise, operator
  skills and the open counter belong to one company (spec 199). A visitor's
  conversation takes the current company of the site/rule that opens it; public
  token reads and writes keep that stored company. Staff objects take the
  current company, and tags and routing stay inside it. Existing rows migrate
  to `company:the`.
- **A visitor's message** is a channel message with no writer. **An operator's
  answer** is a channel message by their account.
- **The offline form** opens the same conversation with state `offline`; the
  message and the address are kept for the team.
- **A transcript** is mailed on request, to the address the visitor gave, at
  most once a minute. It carries both sides and nothing else. When the
  visitor asks, the words go only to an address its owner proved: until then
  the address is mailed a fixed text with a link, at most once a day per
  address whichever chat asks, and the words follow when the link is posted
  from the page it opens. A new address from the bot must be proved
  again. An operator's `livechat.transcript` mails the words as before.
- **The opening gate** makes the conversation's team channel in its own
  transaction, so a refused opening leaves no channel behind.
- **Rate limit:** one conversation takes at most twenty visitor messages a
  minute, and one company opens at most twenty new chats a minute. The open
  count is one row, written in the same transaction as the conversation.
- **Personal data:** the visitor's name and address are erased with the person;
  the words stay in the channel, as a channel's words do.

The widget is served by the site host at `/chat`, with a small script at
`/chat/widget.js`. Nothing is answered while the company has not turned the
chat on.

`tests/company.rs` proves cross-company reads, writes, routing, reports and raw
record sessions, identical public names in two companies, public token source
companies, allowed multi-company work and migration of all seven tables. The
browser walks are `src/apps/web/tests/web-livechat.spec.ts` and
`src/apps/web/tests/web-livechat-rules.spec.ts`.
