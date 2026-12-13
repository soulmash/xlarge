+++
id = "scripts.about"
module = "scripts"
lang = "de"
title = "Eigene Skripte"
screens = ["scripts.list", "scripts.script"]
asks = ["ein kleines Programm bei einem Wareneingang ausführen", "ein Skript genehmigen", "was ein Skript aufrufen darf"]
+++
Ein **Skript** ist ein kleines eigenes Programm, in Rhai. Es läuft im Server mit harten Grenzen und darf nur die Aktionen **aufrufen**, die Sie ihm gegeben haben. Jede Schreibweise steht in der Kette als das Skript, nicht als Sie.

## So geht es
1. Öffnen Sie **Skripte** in der Gruppe **System** und drücken Sie **Neues Skript**. Schreiben Sie den Text und die Aktionen, die es aufrufen darf, durch Kommas getrennt.
2. Lesen Sie den Entwurf. **Genehmigen** Sie ihn. Das kann nur der Inhaber, und nur genau diesen Text.
3. **Führen** Sie ihn von Hand aus, oder abonnieren Sie ein Ereignis wie `stock.received`.

## Gut zu wissen
- Ein Entwurf läuft nicht. Ein geändertes genehmigtes Skript wird ein neuer Entwurf; der genehmigte Text läuft weiter, bis Sie den neuen genehmigen.
- Skripte sind aus, bis der Server mit `XLARGE_SCRIPTS=on` startet.
- Ein Skript kann keine Dateien öffnen, kein Netz erreichen, keine Uhr lesen und keine Zufallszahl ziehen.
