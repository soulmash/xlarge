+++
id = "pos.about"
module = "pos"
lang = "de"
title = "Am Tresen verkaufen"
screens = ["pos.sales", "pos.sale", "pos.tills"]
asks = ["an der Kasse verkaufen", "bar und mit Karte kassieren", "ein Verkauf war falsch, rückgängig machen", "wie viel haben wir heute eingenommen"]
+++
Ein Tresenverkauf geschieht in einem Schritt: Sie fügen hinzu, was der Kunde kauft, nehmen die Zahlung an, und die Ware verlässt das Regal der Kasse, während die Bücher den Erlös, die Umsatzsteuer, das Bargeld und die Karte erfahren.

## So geht es
1. Einmal fügt ein Manager unter **Kaufmännisch**, **Kassen** eine Kasse hinzu: ihren Namen und das Regal, aus dem sie verkauft.
2. Klicken Sie in **Tresenverkäufe** auf **Verkauf beginnen** und wählen Sie die Kasse; einen Kunden nur, wenn der Verkauf für einen ist.
3. Tippen oder scannen Sie den Code jedes Produkts, seine Menge, und klicken Sie auf **Hinzufügen**. Der Preis ist der Listenpreis des Produkts.
4. Klicken Sie auf **Zahlung annehmen**, tippen Sie, was **Bar**, mit **Karte** oder beides gezahlt wurde, und bestätigen Sie. Der Verkauf wird nummeriert, das Wechselgeld angezeigt.
5. Vom Verkauf aus **80-mm-Beleg drucken** oder **Auf A4 drucken**. Die Seite trägt die Nummer, die Zeilen, die Umsatzsteuer je Satz und die Zahlungen. Sie ist kein Fiskalbeleg.
6. Wo die Rechnungsstellung an ist und der Verkauf einen Kunden nennt, schreibt **Rechnung erstellen** einen e-Archiv-Entwurf mit den Zeilen des Verkaufs, bereits durch den Verkauf bezahlt. Ein Kunde im Ausland oder ein E-Rechnungsnutzer wird abgelehnt: schreiben Sie diese Rechnung im Rechnungsbildschirm. Eine Rechnung je Verkauf.

## Gut zu wissen
- Ein Produkt ohne Listenpreis oder Umsatzsteuersatz kann hier nicht verkauft werden; legen Sie beides zuerst am Produkt fest.
- Zu einem anderen Preis als dem der Liste verkauft nur ein Manager oder der Inhaber.
- Hat das Regal die Menge einer Zeile nicht, wird der Verkauf nicht abgeschlossen und nichts verlässt das Regal.
- Ein abgeschlossener Verkauf wird nie geändert. Ein Manager oder der Inhaber macht ihn mit einem Grund rückgängig: die Ware geht ins Regal zurück, das Geld aus den Büchern.

- Eine Kasse ist nur in einer Sitzung offen: das gezählte Anfangsgeld, die Verkäufe, dann das gezählte Schlussgeld. Eine Sitzung je Kasse; der Z-Bericht einer geschlossenen Sitzung ändert sich nie.
- Bar, Karte und Überweisung können sich die Zahlung teilen; sie müssen den Gesamtbetrag ergeben, und das Wechselgeld kommt aus dem Bargeld.
- Eine Zeile oder der ganze Beleg kann einen Rabatt bis zur Rabattgrenze der Kasse tragen; darüber wird eine Führungskraft gefragt.
- Ein Kassierer mit PIN meldet sich damit an der Kasse an, und der Beleg druckt den Namen. Fünf falsche Versuche sperren die PIN fünfzehn Minuten.
- Die Schnelltasten einer Kasse sind die Produkte, die sie als Schaltflächen führt.
- Der Beleg druckt in der Sprache des Arbeitsbereichs: Türkisch, Englisch oder Deutsch.
- Ein Thekenkiosk ist die Karte ohne Tisch. Der Gast wählt hier essen oder mitnehmen, zahlt mit dem Zahlungslink oder an der Kasse und erhält eine Bestellnummer. Die Bestellung wartet auf das Personal. Der Bildschirm kehrt nach neunzig Sekunden zum Ruhebild zurück.
- Solange der Zahlungslink eines Verkaufs offen ist oder abgelaufen, aber nicht storniert, ist der Verkauf festgehalten: Keine Zeile kommt hinzu oder fällt weg, kein Rabatt und kein Trinkgeld wird gegeben, und die Rechnung wird nicht geteilt. Der Gast zahlt den Betrag, den der Link zeigt. Ist der Link storniert, lässt sich der Verkauf wieder ändern.
