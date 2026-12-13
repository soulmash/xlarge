+++
id = "esign.about"
module = "esign"
lang = "en"
title = "Electronic signatures"
screens = ["esign.list", "esign.rights", "esign.one"]
asks = ["generate the signing key", "who may sign a report", "check a signature"]
+++
A **signature** records what was signed, who signed it, and why. It is kept as it was written.

## How to do it
1. Open **Signatures** in the **Quality** group and press **Generate the key**. The private half stays sealed on the server.
2. Open **Who may sign** and grant a role, or one person, the kind and the meaning. A signature outside that list is refused.
3. On **Signatures**, name the document, the meaning, and your password again. Three wrong passwords lock signing for fifteen minutes.

## Good to know
- A signature is never changed and never deleted. Taking a right away leaves the signatures already made.
- Anyone can open the verification page for a signature, with no account. It shows the signer's name and nothing else about the person. The public key is on that page, so the signature can be checked offline.
- This is an ordinary electronic signature. A qualified one is not made here.
