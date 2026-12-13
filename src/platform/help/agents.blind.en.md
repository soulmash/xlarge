+++
id = "agents.blind"
module = "agents"
lang = "en"
title = "Gizli mod: what the model sees, and what it does not"
screens = ["shell.dashboard"]
asks = ["what is gizli mode", "does the model see my data", "what is sent to the model", "when does full mode come", "what are the assistant's limits"]
+++
**Gizli mod** is YerlyBot's default, free way of working. The model does not see your business's records; it sees only your question and which tools it may use. That is what **the model never sees your data** means.

## What the model sees
- The words you wrote, with names of people, products and companies, e-mail addresses, phone numbers, IBANs, tax and identity numbers, plates, card numbers and long numbers replaced by a **reference**. The model reads `@n1`, not the name.
- The **names** and short descriptions of the tools it may use.
- After each step, only three things: that it was **done**, a **reference**, and how many **records** there are.

## What the model does not see
- Any value inside your records: a name, an amount, a phone number, an address, a note, a line.
- What a tool answered. Reports and lists are drawn on your screen; the model does not read them.
- Anything of another workspace.

## What was sent to the model
Under every answer is a **What was sent to the model** link. It opens everything the model was sent for that ask: your words in their blind-mode form, the tool calls, the "done / reference / count" lines it was told, and the tool names. This is kept with the conversation for **30 days** and can be read by **the person who asked** alone. The workspace's owner, another person, an agent key and the company door cannot read it. The company console sees counts only, never text.

## Limits
- On the demo one person may ask **30** questions an hour and **200** a day; one workspace may ask **2,000** a day.
- One ask has a token ceiling and a **60-second** budget.
- If the provider is down or a limit is spent, the box says so in plain words; it does not retry in a loop. You can go to the help articles or to **Write to the team**.
- In blind mode the model is still sent your words. So every request is also scanned for record values and personal patterns; if one is found, the request is not sent.

## Full mode
**Full mode** does not exist yet; its button says **Coming soon**. It will come later as a paid provider that does not train on the data and signs a data processing agreement. Until then everybody works in Gizli mod, and on the company's model the level never rises above blind.
