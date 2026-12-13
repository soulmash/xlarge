+++
id = "procedures.procedures"
module = "procedures"
lang = "de"
title = "Verfahren"
screens = ["procedures.procedures", "procedures.procedure", "procedures.executions", "procedures.execution"]
asks = ["ein Verfahren öffnen", "wer eine Ausführung freigeben darf", "ob eine Prüfung geändert werden kann"]
+++
Ein **Verfahren** ist eine nummerierte Liste von Schritten, jeder mit einer Prüfung. Eine **Ausführung** ist ein Lauf einer aktiven Fassung.

## So geht es
1. **Verfahren öffnen** drücken. Jeden Schritt als `Anweisung | Prüfung` schreiben, eine Zeile je Schritt.
2. Es öffnen und **Aktivieren** drücken. Ein aktives Verfahren nimmt keine weiteren Schritte an. **Neue Fassung** öffnet die nächste Fassung als Entwurf und kopiert die Schritte.
3. **Starten** drücken. Jede Prüfung eintragen, dann **Abschließen** drücken.
4. Eine andere Person drückt **Prüfen**, dann **Freigeben**.

## Gut zu wissen
- Wer die Ausführung gemacht hat, darf sie nicht prüfen und nicht freigeben.
- Eine eingetragene Prüfung bleibt. Sie wird nicht umgeschrieben und der Schritt nicht gelöscht.
- Eine Ausführung kopiert die Fassung, mit der sie begann. Eine spätere Fassung ändert sie nicht.
