+++
id = "rules.about"
module = "rules"
lang = "de"
title = "Regeltabellen, die einen Wert beantworten"
screens = ["rules.list", "rules.one"]
asks = ["wer genehmigt nach Betrag", "Rabatt aus Kundengruppe und Betrag", "Regeltabelle vor der Nutzung ausprobieren", "erster Genehmigungsschritt aus einer Tabelle"]
+++
Eine **Regeltabelle** beantwortet einen Wert aus den Eingaben, die Sie nennen — gleich, in einer Liste oder zwischen zwei Zahlen. Die erste passende Zeile gewinnt; hält keine, antwortet der Standard der Tabelle. Genehmigungsstufen und eigene Felder können eine Tabelle lesen.

## So geht es
1. Öffnen Sie **Regeltabellen** in der Gruppe **System** und wählen Sie **Neue Regeltabelle**.
2. Geben Sie **Name** und **Schlüssel**, listen Sie die **Eingaben** durch Kommas, und optional **Wenn keine Zeile zutrifft**.
3. Auf der Tabelle **Zeile hinzufügen**: schreiben Sie **Wenn** so, wie man es sagt (`amount between 0 and 999.99`, `group = gold`, eine Bedingung pro Zeile) und die **Antwort**.
4. **Tabelle ausprobieren** mit Beispielwerten, bevor eine Stufe oder ein Feld sie nutzt. Unter **Freigabestufen** setzen Sie **Oder zuerst entscheidet, wen die Regeltabelle nennt**, wenn Betrag (oder andere Eingaben) nennen soll, wer zuerst entscheidet.

## Gut zu wissen
- Zeilen werden in der gezeigten Reihenfolge gefragt; die erste, deren Bedingungen alle halten, antwortet.
- Eine Tabelle, die eine Stufe oder ein Feld noch liest, lässt sich erst entfernen, wenn sie dort abgenommen ist.
- Die Tabelle nennt eine Rolle oder eine andere Antwort; die Betragsschwelle setzt sie nicht allein — gilt beides, behält die Stufe ihren eigenen ab-Betrag.
