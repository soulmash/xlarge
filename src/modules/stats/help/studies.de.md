+++
id = "stats.studies"
module = "stats"
lang = "de"
title = "Messsystemanalyse, Fähigkeit und Versuche"
screens = ["stats.studies", "stats.msa", "stats.capabilities", "stats.capability", "stats.experiments", "stats.experiment"]
asks = ["eine Messsystemanalyse öffnen", "einen Fähigkeitsindex lesen", "die Effekte eines Faktoriells lesen"]
+++
Eine **Messsystemanalyse** misst dieselben Teile, von denselben Prüfern, mehr als einmal. Eine **Fähigkeitsstudie** vergleicht ein Merkmal mit seinen Grenzen. Ein **Versuch** ist ein volles Faktoriell: jede Kombination der Faktoren, gleich oft.

## So geht es
1. **Studie öffnen** drücken. Einen Messwert je Zeile schreiben: Prüfer, Teil, Wiederholung, Wert. Zum Beispiel `A, 1, 1, 0.29`.
2. Die Studie öffnen. %GRR und die Zahl der unterscheidbaren Kategorien lesen. Unter 10 ist annehmbar, bis 30 bedingt, darüber nicht.
3. Für die Fähigkeit die Grenzen schreiben und einen Wert je Zeile. Cp, Cpk, Pp, Ppk und das Histogramm lesen.
4. Für einen Versuch die Faktoren schreiben, etwa `A, B, C`, und einen Lauf je Zeile: die Antwort, dann −1 oder 1 je Faktor. Mittelwert und Effekte lesen.

## Gut zu wissen
- Die Zahlen werden berechnet, wenn Sie die Studie öffnen. Sie werden nicht gespeichert.
- Die Läufe eines Versuchs werden einmal geordnet, beim Öffnen, und diese Ordnung bleibt.
- Ein Faktoriell hier ist ein volles 2^k, von zwei Faktoren bis sechs. Eine fehlende Kombination wird abgelehnt.
