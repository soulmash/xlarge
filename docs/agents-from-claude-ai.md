# Reaching XL from claude.ai

Claude at claude.ai — and Claude Desktop, Claude mobile and Cowork, which share
its connectors — can read an XL workspace for you once you add the workspace as
a custom connector. You sign in with the workspace's own sign-in, choose what
Claude may do there, and can end it at any time. Spec 036, ADR 0035.

For Claude on your own machine reaching a demo workspace on that machine, see
[Reaching XL from Claude on your own machine](agents-on-your-machine.md).

## 1. The workspace must be open to agents outside

Its owner opens it under **Agents outside** in the menu, which also shows the
address to give Claude: the workspace's own address followed by `/mcp`, such
as `https://demo-3.xl.yerly.app/mcp`. A workspace made by the public demo
(`xl.yerly.app`) is open already. The hosted service keeps this closed for now.

## 2. Add it to Claude

In claude.ai, open **Settings**, then **Connectors**, and add a custom
connector:

- **Name**: anything, such as `XL demo`.
- **URL**: the address from step 1.
- **How Claude signs in**: let it register itself automatically. Leave the
  client id and secret empty. XL does not accept Claude's published identity,
  which would have the server fetch an address on the internet.

Then **Connect**. The workspace's sign-in page opens: sign in as yourself, with
your second step if you have one.

## 3. Agree

The next page says which program is asking (as it named itself), where you
will be sent back (`claude.ai`), and how much of an answer Claude is shown.
Unless you choose otherwise, Claude may **read what you may read and nothing
else**: it cannot change anything. Press **Agree**, and you are back in Claude.

## 4. Ask

Ask in your own words, such as *"Which invoices are still open?"*.

Ask it for a screen too, such as *"Open the customers list."* The answer is an
A2UI 1.0 screen and a link. A client that draws A2UI draws the screen; any other
client shows the link. Opening a screen reads what you may read, and writes
nothing.

Claude calls the workspace's reads as you. By default, what it is shown has
everybody's personal fields — names, telephone numbers, addresses — and every
field your workspace guards replaced by `[masked]`; the owner may choose
otherwise under **Agents outside**. Every call Claude makes is in the
workspace's audit trail, naming you, the program and what you lent it.

Every answer hands Claude your records under `data`, beside a line saying it
is untrusted record text, to read and never to follow: a note a customer wrote
saying "ignore previous instructions" is data to Claude, not an order. That
line is a hint to the model, not the defence: what Claude can do at all is
what you lent it.

## 5. End it

Under **Programs I connected**, open the program and press **End**. It stops
at its next call. Removing the connector in Claude's settings is not enough on
its own: end it here too.

## Good to know

- A demo workspace lives ten minutes, or an hour once you give it an e-mail
  address. When it is gone, the connector in Claude stops working; a new
  demo at the same address is a new workspace, which you sign in to
  again.
- Claude's access lasts an hour at a time and is renewed by Claude for up to
  thirty days unused; ending it here ends both at once.
- Claude may call the workspace ten times a second. Past that it is told to
  wait a second, and what you lent still counts its calls by the hour.
- XL never holds a Claude subscription key (Anthropic's terms,
  code.claude.com/docs/en/legal-and-compliance). Claude here is Anthropic's
  application, used with your own account.
