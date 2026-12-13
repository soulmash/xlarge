+++
id = "mail.server"
module = "mail"
lang = "de"
title = "Ihr eigener Mailserver"
screens = ["mail.server"]
asks = ["smtp einrichten", "eigenen Mailserver verwenden", "E-Mails gehen nicht raus", "Test-E-Mail senden", "welcher Port für smtp", "smtp Passwort ändern"]
+++
Auf einem eigenen Server trägt der Inhaber den Mailserver ein, über den die E-Mails des Arbeitsbereichs gehen: Berichte an Kunden, Anmeldecodes und Einladungen. Beim gehosteten Dienst wird der Mailserver des Dienstes verwendet, und hier wird keiner eingetragen.

## So geht es
1. Öffnen Sie im Menü unter **System** den **Mailserver**.
2. Geben Sie nur den Namen des Servers ein, etwa `smtp.acme.example`, und seinen **Port**: meist 587 mit **STARTTLS** oder 465 mit **TLS von Anfang an**.
3. Geben Sie **Konto** und **Passwort** ein und die **Absenderadresse**. Drücken Sie **Speichern**.
4. Drücken Sie **Mir eine Test-E-Mail senden**. Sie geht an Ihre eigene Adresse, und der Bildschirm sagt, was der Mailserver geantwortet hat.

## Gut zu wissen
- Das Passwort wird versiegelt aufbewahrt und nie wieder gezeigt; der Bildschirm sagt nur, dass eines aufbewahrt ist. Lassen Sie das Feld leer, um es zu behalten, oder geben Sie ein neues ein.
- Gmail und Outlook melden sich mit einem versiegelten Aktualisierungstoken an, nicht mit einem Passwort. Das Zugriffstoken wird erneuert, bevor es abläuft. Ein vom Anbieter widerrufenes Recht ist ein klarer Fehler, und der Inhaber gibt ein neues Aktualisierungstoken ein. Lassen Sie Client-Geheimnis und Aktualisierungstoken zusammen leer, um das Recht zu behalten.
- **Keine** Verschlüsselung ist nur für ein Relay im eigenen Netz ohne Konto: Ein Passwort geht nie unverschlüsselt durchs Netz.
- Hat der Betreiber des Servers in seinen Einstellungen einen Mailserver festgelegt, geht jede E-Mail über diesen, und der Bildschirm sagt es.
- Ein abgelehntes Passwort sagt die Test-E-Mail sofort. Wartende E-Mails werden erneut versucht; korrigieren Sie das Konto, und sie gehen.
