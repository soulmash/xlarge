+++
id = "scripts.about"
module = "scripts"
lang = "en"
title = "Your own scripts"
screens = ["scripts.list", "scripts.script"]
asks = ["run a small program on a receipt", "approve a script", "what a script may call"]
+++
A **script** is a small program of your own, written in Rhai. It runs inside the server with hard limits, and it may **call** only the actions you granted it. Every write is in the chain as the script, never as you.

## How to do it
1. Open **Scripts** in the **System** group and press **New script**. Write the text and the actions it may call, apart by commas.
2. Read the draft. **Approve** it. Only the owner can, and only that exact text.
3. **Run** it by hand, or subscribe it to an event such as `stock.received`.

## Good to know
- A draft does not run. Changing an approved script starts a new draft; the approved text keeps running until you approve the new one.
- Scripts are off until the server is started with `XLARGE_SCRIPTS=on`.
- A script cannot open files, reach the network, read the clock or draw a random number.
