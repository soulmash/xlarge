+++
id = "crm.whatsapp"
module = "crm"
lang = "de"
title = "WhatsApp am Lead und am Deal"
screens = ["crm.whatsapp", "crm.lead", "crm.deal"]
asks = ["wie antworte ich einem Kunden auf WhatsApp", "wie lange kann ich auf eine WhatsApp-Nachricht antworten", "wer bezahlt WhatsApp-Nachrichten", "wie richte ich WhatsApp ein", "warum ist der Senden-Knopf zu"]
+++
WhatsApp zeigt die Nachrichten eines Kunden am Lead, zu dem die Nummer gehört, und am Deal, den dieser Lead geöffnet hat. Eine Nummer, die der Arbeitsbereich nicht kennt, wird ein Lead in der ersten Stufe mit der Quelle **WhatsApp**, und die Verantwortlichen werden einmal benachrichtigt. Derselbe Verlauf erscheint nicht an einem anderen Deal.

## Einrichten
1. Im Menü unter **System** **WhatsApp** öffnen.
2. Der Inhaber schaltet ein und nennt die öffentliche `https`-Adresse dieses Servers und was seine Meta-App enthält: die **Telefonnummer-ID**, das **Zugriffstoken**, das **App-Geheimnis** und das **Prüftoken**.
3. Die Token und das App-Geheimnis werden mit dem Siegel-Schlüssel dieses Servers versiegelt und nie wieder gezeigt. Ein Server ohne Siegel-Schlüssel bietet keine Verbindung an. Bis der Schalter an ist, wird nichts gesendet und der alte Link **Auf WhatsApp schreiben** bleibt.

## Wer bezahlt
- Der Arbeitsbereich zahlt direkt an Meta, auf dem WhatsApp-Business-Konto, das er geöffnet hat. XL verkauft keine Nachrichten und schickt die Worte eines Kunden nie über ein Konto von Yerly.
- Der Arbeitsbereich braucht eine Zahlungsmethode im Meta-Konto, sonst werden seine Antworten vielleicht nicht zugestellt.
- Eine Antwort ist eine Service-Nachricht: seit dem 1. Oktober 2026 sind die ersten 1.000 im Monat je Nummer kostenlos, spätere werden zu Metas Tarif berechnet. Die Nachrichten des Kunden sind kostenlos.
- Meta kann die Tarife jedes Quartal ändern. Der Einrichtungsbildschirm verlinkt Metas Tariftabelle und nennt keinen eigenen Betrag.
- Meta verlangt, dass der Kunde seine Nummer gegeben und der Nachricht zugestimmt hat. Diese Zustimmung ist die Pflicht des Arbeitsbereichs.

## Das 24-Stunden-Fenster
- Eine Antwort kann nur innerhalb von 24 Stunden nach der letzten Nachricht des Kunden gehen. Jede neue Nachricht von ihm öffnet das Fenster wieder.
- Die Karte zeigt, wie viel Zeit bleibt. Ist das Fenster zu, ist der Senden-Knopf aus und sagt warum. Der Server prüft das Fenster ebenfalls, damit eine späte Sendung abgelehnt wird und Meta nicht aufgerufen wird.
- In dieser Version gibt es keine Vorlagen. Der Betrieb kann kein Gespräch aus dem Panel beginnen: für eine erste Nachricht oder einen Kunden, der länger als 24 Stunden still ist, öffnet der alte Link **Auf WhatsApp schreiben** außerhalb des Panels.

## Wer geschrieben hat
- Meta nennt die Person über die Telefonnummer, über eine betriebsgebundene Benutzer-ID oder über beides. Der Verlauf hält beides. Eine später eintreffende Nummer wird in denselben Verlauf und Lead geschrieben und öffnet keinen zweiten.
- Eine Antwort geht an die Benutzer-ID, wenn der Verlauf eine hat, sonst an die Nummer.
- Ein Verlauf ohne Nummer zeigt den Profilnamen, den die Nachricht trägt, und zeichnet keinen Link **Auf WhatsApp schreiben**, weil dieser Link eine Nummer braucht.

## Persönliche Daten
- Die Nummer, die Benutzer-ID, der von der Nachricht getragene Profilname und der Text sind persönlich. Sie werden erklärt, in einem Export mitgeführt und mit dem Lead gelöscht; der Titel des Leads bleibt.
- Die Kette hält fest, dass eine Nachricht empfangen oder gesendet wurde, niemals ihre Worte.

Nichts sendet von selbst. Ein Mensch drückt Senden. Der Stufen-Roboter und jeder Job werden abgelehnt.
