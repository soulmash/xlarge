+++
id = "accounting.books"
module = "accounting"
lang = "en"
title = "e-Defter is not in this build"
screens = ["accounting.trial_balance"]
asks = ["download the berat", "e-ledger for a closed month", "sign the berat"]
+++
e-Defter, KDV-1 and Ba-Bs belong to enterprise filing. This build writes no berat and sends none. The journal stays. For a month, this screen offers the trial balance it already has.

## How to do it
1. Open **Trial balance**.
2. Choose the days and show the rows. Take the screen away as a spreadsheet or a printed page, as before.
3. The screen says e-Defter is enterprise. No berat is written here.

## Good to know
- Nothing here is signed. This build holds no signing key, and the server does not sign.
- There is no send button. The download on this screen is the trial balance, and it draws no credit.
- An open month is not turned into a file either. The books can still change.
