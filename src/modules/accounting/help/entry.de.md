+++
id = "accounting.entry"
module = "accounting"
lang = "de"
title = "Einen Buchungssatz erfassen und stornieren"
screens = ["accounting.entries", "accounting.entry"]
asks = ["manuelle Buchung eintragen", "falsche Buchung rückgängig machen", "neues Konto im Kontenrahmen anlegen", "nur TFRS IFRS oder VUK anpassen"]
+++
Ausgestellte Rechnungen, Zahlungen und Rückgaben gelangen von selbst ins Journal. Für alles andere, etwa den Anfangsbestand der Kasse oder eine Korrektur, erfassen Sie einen Buchungssatz von Hand.

Jeder gewöhnliche Buchungssatz beginnt als verknüpftes Paar mit denselben Zeilen in **VUK** und **TFRS/IFRS**. Die Buchhaltung kann außerdem mit der Aktion `accounting.adjust` eine ausgeglichene Anpassung zum Basis-Buchungssatz nur in einem dieser Ledger erfassen. Die Aktion verlangt Ledger, Datum, Grund, einen stabilen Wiederholungsschlüssel und Zeilen in ganzen kleinsten Währungseinheiten. Eine Wiederholung mit demselben Schlüssel gibt dieselbe Anpassung zurück.

## So geht es
1. Öffnen Sie im Menü unter **Kaufmännisch** den Eintrag **Journal** und klicken Sie auf **Buchung erfassen**.
2. Geben Sie das **Datum** ein (leer bedeutet heute) und eine **Beschreibung**.
3. Wählen Sie **Soll-Konto** und **Haben-Konto** aus dem Kontenplan und geben Sie den **Betrag** ein.
4. Klicken Sie erneut auf **Buchung erfassen** und dann auf **Ja, fortfahren**. Der Buchungssatz erhält eine Nummer wie YEV-2026-000001.
5. Zum Korrigieren öffnen Sie den Buchungssatz in der Liste und klicken auf **Stornieren**. Geben Sie **Datum** und **Grund** ein und bestätigen Sie: Ein neuer Buchungssatz spiegelt jede Zeile des alten.

## Gut zu wissen
- Ein erfasster Buchungssatz wird nie geändert oder gelöscht; die einzige Korrektur ist das Storno. Jeder Buchungssatz wird nur einmal storniert.
- Das Storno eines Basis-Buchungssatzes storniert sein Paar. Das Storno einer Ledger-Anpassung schreibt dagegen nur in ihrem Ledger die Gegenbuchung und verlangt einen Grund.
- Eine Ledger-Anpassung ändert weder ihre Basis noch das andere Ledger. Grund, Verfasser, Datum, Zeilen und Verknüpfungen stehen in der Prüfkette.
- In einen abgeschlossenen Monat wird nichts gebucht; auch ein Storno geht in einen offenen.
- Die Seite eines Buchungssatzes zeigt seine Zeilen mit Soll und Haben, wer ihn erfasst hat und gegebenenfalls sein Storno.
- Die Spalte **Herkunft** sagt, ob er **Manuell**, aus einem Beleg **Gebucht**, eine **Ledger-Anpassung** oder ein **Storno** ist.
- Fehlt ein Konto, fügen Inhaber oder Manager es unter **Kontenplan** mit **Konto hinzufügen** hinzu oder laden alle amtlichen Konten mit **Einheitskontenrahmen laden**. Das Laden fügt nur eine fehlende Nummer hinzu; ein gesetzter Name bleibt. Die Nummer folgt dem Einheitskontenrahmen: drei Ziffern, Unterkonten nach Punkten. Ein Konto wird archiviert, nie gelöscht.
