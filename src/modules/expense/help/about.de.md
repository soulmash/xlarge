+++
id = "expense.about"
module = "expense"
lang = "de"
title = "Spesen: Abrechnungen mit Belegen, von einer anderen Person genehmigt und bezahlt"
screens = ["expense.list", "expense.review", "expense.claim", "expense.line", "expense.categories", "expense.category"]
asks = ["mein Taxi und Hotel abrechnen", "warum kann ich meine eigene Abrechnung nicht genehmigen", "lies einen Beleg für mich", "wohin wird eine Ausgabe gebucht"]
+++
Eine **Spesenabrechnung** ist, was Sie in einem Monat für das Unternehmen aus eigener Tasche bezahlt haben und zurückhaben möchten: jede Ausgabe ein Tag, eine Art, der bezahlte Betrag mit Umsatzsteuer, eine Notiz und der Beleg. Jedes Unternehmen nummeriert seine eigenen, wie MSR-2026-0001, und eine Abrechnung geht vom Entwurf zu „wartet auf Genehmigung", dann zu genehmigt, dann zu bezahlt.

## So geht es
1. Öffnen Sie **Meine Spesen** in der Gruppe **Konto** und drücken Sie **Neue Abrechnung**. Geben Sie **Wofür** und den **Monat** an und drücken Sie **Neue Abrechnung**.
2. Drücken Sie auf dem Bildschirm der Abrechnung **Ausgabe hinzufügen**: **Tag**, **Art**, **Bezahlter Betrag** mit Umsatzsteuer, der Satz der **Umsatzsteuer**, eine **Notiz** und das Foto oder PDF des **Belegs**. Fügen Sie so viele hinzu, wie es gibt.
3. Wo der Arbeitsbereich einen Assistenten hat, nimmt **Beleg lesen** das Foto des Belegs und schreibt die Ausgabe für Sie: Tag, Betrag und Umsatzsteuer, die er fand, markiert als **Aus dem Beleg gelesen**. Öffnen und prüfen Sie sie; jede Änderung nimmt die Markierung weg.
4. Drücken Sie **Einreichen**. Danach ändern sich ihre Ausgaben nicht mehr, und die Führungskräfte erfahren es.
5. Eine Führungskraft oder der Inhaber öffnet **Spesenabrechnungen** in der Gruppe **Kaufmännisch**, öffnet die Abrechnung und drückt **Genehmigen** oder **Zurückgeben** mit einem **Grund**. Eine zurückgegebene Abrechnung ist wieder ein Entwurf: berichtigen und erneut einreichen.
6. Ist das Geld gezahlt, drücken sie **Als bezahlt erfassen** und geben das Konto an, von dem gezahlt wurde: 100 für die Kasse, 102 für die Bank.

## Gut zu wissen
- Niemand genehmigt die eigene Abrechnung, auch keine Führungskraft und nicht der Inhaber: das tut jemand anderes.
- Genehmigt gehen die Ausgaben jeder Art auf ihr eigenes Konto (770, wenn der Inhaber in **Spesenarten** nichts anderes sagt), die Umsatzsteuer auf 191 und was Ihnen geschuldet wird auf 335. Bezahlt wird 335 gegen das Konto ausgeglichen, von dem gezahlt wurde. Die Buchungen erreichen das Journal mit dem nächtlichen Buchungslauf.
- Von hier wird nichts gezahlt: **Als bezahlt erfassen** sagt, dass das Unternehmen per Bank oder bar gezahlt hat.
- Eine Abrechnung wird nie gelöscht, eine bezahlte bleibt, wie sie ist. Die Notiz zu einer Ausgabe gehört Ihnen und geht mit Ihrem Konto, wenn es gelöscht wird.
- Eine Führungskraft berechnet eine genehmigte oder bezahlte Abrechnung an einen Kunden weiter. Jede Ausgabe wird eine Zeile auf dem offenen Kundenauftrag (bestätigt und noch nicht abgerechnet). Mehrere offene Aufträge fragen, welcher. Gibt es keinen offenen Auftrag, kommen die Zeilen auf einen neuen Rechnungsentwurf. Der Betrag der Zeile ist die Ausgabe ohne Umsatzsteuer, und ihre Umsatzsteuer ist das Weiterberechnungsprodukt der Art. Setzen Sie zuerst **Weiterberechnungsprodukt** an der Art. Die Umsatzsteuer kann auf der Verkaufszeile noch geändert werden. Ein zweiter Klick schreibt nichts weiter.
