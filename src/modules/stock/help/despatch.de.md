+++
id = "stock.despatch"
module = "stock"
lang = "de"
title = "Die Datei eines Lieferscheins"
screens = ["stock.delivery"]
asks = ["e-Despatch herunterladen", "wo ist die e-Despatch-Datei", "Lieferschein senden"]
+++
Ein Lieferschein behält die IRS-Nummer, die er bekam, und das PDF, das er schon druckt. Daneben lädt der Schein eine Datei herunter. Die Kennung der Datei ist die eigene Kennung des Scheins, ihre Nummer ist die steuerliche Serie. Sie ist kein GİB-e-Despatch.

## So geht es
1. Öffnen Sie den Lieferschein unter **Lieferscheine**.
2. **Herunterladen** druckt das PDF, wie bisher. Die Nummer des Scheins ändert sich nicht.
3. **Datei herunterladen** speichert die Datei des Scheins. Sie noch einmal zu schreiben speichert dieselben Bytes. Der Verkäufer ist die gespeicherte steuerliche Angabe. Ein Schein ohne Positionen hat keine Datei.

## Gut zu wissen
- Das datierte Paket liegt in diesem Produkt nicht, also nutzt die Datei die eigenen Namen dieses Produkts. Der Bildschirm sagt, dass sie kein GİB-e-Despatch ist.
- Auf dem Schein gibt es keinen Senden-Knopf und keinen Sendestatus. In diesem Repository liegt kein veröffentlichter Upload-Pfad.
- Die Serie beginnt mit EIR: drei Zeichen, das Jahr und neun Ziffern. Der Schalter bei den steuerlichen Angaben muss nicht an sein. Der Schein und sein PDF warten nicht darauf.
