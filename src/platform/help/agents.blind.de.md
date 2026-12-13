+++
id = "agents.blind"
module = "agents"
lang = "de"
title = "Gizli mod: Was das Modell sieht und was nicht"
screens = ["shell.dashboard"]
asks = ["was ist gizli mod", "sieht das modell meine daten", "was wird an das modell gesendet", "wann kommt der vollmodus", "welche grenzen hat der assistent"]
+++
**Gizli mod** ist die standardmäßige und kostenlose Arbeitsweise von YerlyBot. Das Modell sieht die Datensätze Ihres Betriebs nicht; es sieht nur Ihre Frage und welche Werkzeuge es benutzen darf. Das heißt: **das Modell sieht Ihre Daten nicht**.

## Was das Modell sieht
- Die Wörter, die Sie geschrieben haben – aber Namen von Personen, Produkten und Firmen, E-Mail-Adressen, Telefonnummern, IBANs, Steuer- und Ausweisnummern, Kennzeichen, Kartennummern und lange Zahlen sind durch eine **Referenz** ersetzt. Das Modell liest `@n1`, nicht den Namen.
- Die **Namen** und kurzen Beschreibungen der Werkzeuge, die es benutzen darf.
- Nach jedem Schritt nur drei Dinge: dass es **erledigt** ist, eine **Referenz** und wie viele **Datensätze** es sind.

## Was das Modell nicht sieht
- Keinen Wert aus Ihren Datensätzen: keinen Namen, Betrag, keine Telefonnummer, Adresse, Notiz oder Zeile.
- Was ein Werkzeug geantwortet hat. Berichte und Listen werden auf Ihrem Bildschirm gezeichnet; das Modell liest sie nicht.
- Nichts aus einem anderen Arbeitsbereich.

## An das Modell gesendet
Unter jeder Antwort steht ein Link **An das Modell gesendet**. Er öffnet alles, was das Modell für diese Frage bekommen hat: Ihre Wörter in der Form des Gizli mod, die Werkzeugaufrufe, die Zeilen „erledigt / Referenz / Anzahl“, die es erfahren hat, und die Werkzeugnamen. Das wird **30 Tage** mit dem Gespräch aufbewahrt und ist **nur für die Person lesbar, die gefragt hat**. Der Inhaber des Arbeitsbereichs, eine andere Person, ein Agentenschlüssel und die Firmenpforte können es nicht lesen. Die Firmenkonsole sieht nur Zahlen, nie Text.

## Grenzen
- In der Demo darf eine Person **30** Fragen pro Stunde und **200** pro Tag stellen; ein Arbeitsbereich darf **2.000** pro Tag stellen.
- Eine Frage hat eine Obergrenze an Tokens und ein Budget von **60 Sekunden**.
- Ist der Anbieter nicht erreichbar oder ein Limit aufgebraucht, sagt die Box es in einfachen Worten; sie versucht es nicht in einer Schleife erneut. Sie können zu den Hilfeartikeln oder zu **An das Team schreiben** gehen.
- Im Gizli mod werden Ihre Wörter trotzdem an das Modell gesendet. Deshalb wird jede Anfrage zusätzlich nach Datensatzwerten und persönlichen Mustern durchsucht; wird ein Wert gefunden, wird die Anfrage nicht gesendet.

## Vollmodus
Den **Vollmodus** gibt es noch nicht; seine Schaltfläche sagt **Bald**. Er kommt später als kostenpflichtiger Anbieter, der mit den Daten nicht trainiert und eine Vereinbarung zur Datenverarbeitung unterzeichnet. Bis dahin arbeiten alle im Gizli mod, und beim Modell der Firma steigt die Stufe nie über blind.
