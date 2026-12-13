+++
id = "loyalty.about"
module = "loyalty"
lang = "de"
title = "Wie Treue funktioniert"
screens = ["loyalty.programs", "loyalty.cards", "loyalty.codes"]
asks = ["wie sammelt ein Kunde Punkte", "wie gebe ich eine Geschenkkarte aus", "wo wird ein Code verwendet"]
+++
Ein Treueprogramm sagt, was ein Kunde bekommt: Punkte für jeden Kuruş, eine Gratismenge für eine gekaufte Menge, einen Prozentrabatt, eine Geschenkkarte oder ein E-Wallet-Guthaben.

Gib eine Karte unter **Treuekarten** aus, wenn ein Kunde beitritt. Eine Punktekarte folgt dem Kunden und sammelt bei jeder bestätigten Bestellung und jedem abgeschlossenen Kassenverkauf. Eine Geschenkkarte oder ein E-Wallet wird in ganzen Kuruş aufgeladen und zahlt an der Kasse.

Gib einen Code unter **Treuecodes** aus, wenn eine Kampagne läuft. Ein Code, der nur einmal gilt, wird einmal verbraucht: Die Datenbank verweigert die zweite Verwendung, auch wenn zwei Kassen gleichzeitig drücken.

Präsentiere einen Code auf einem Angebot, einer Bestellung oder einem Kassenverkauf mit `loyalty.apply`. Das Modul des Dokuments schreibt den Rabatt, und der Verlauf der Karte hält fest, was geschah.
