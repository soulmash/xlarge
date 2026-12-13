+++
id = "stock.despatch"
module = "stock"
lang = "en"
title = "A delivery note's file"
screens = ["stock.delivery"]
asks = ["download an e-despatch", "where is the e-despatch file", "send a delivery note"]
+++
A delivery note keeps the IRS number it was given and the PDF it already prints. Beside those, the note downloads a file. The file's id is the note's own id, and its number is the fiscal series. It is not a GİB e-despatch.

## How to do it
1. Open the delivery note from **Delivery notes**.
2. **Download** prints the PDF, as before. The note's number does not change.
3. **Download the file** saves the note's file. Writing it again saves the same bytes. The seller is the fiscal identity that is stored. A note with no lines has no file.

## Good to know
- The dated package is not in this product, so the file uses this product's own names. The screen says it is not a GİB e-despatch.
- There is no send button and no send state on the note. No published upload path is in this repository.
- The series starts as EIR: three letters, the year and nine digits. The switch on the fiscal identity does not have to be on. The note and its PDF do not wait for it.
