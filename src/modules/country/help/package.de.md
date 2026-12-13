+++
id = "country.about"
module = "country"
lang = "de"
title = "Ein Länderpaket wählen"
screens = ["country.package"]
asks = ["welches Land dieser Arbeitsbereich nutzt", "den türkischen Kontenrahmen laden"]
+++
Ein Länderpaket ist der Kontenrahmen, die Steuersätze und die Exportposition, die ein Arbeitsbereich lädt. Die Türkei (`tr`) ist das einzige Paket, das diese Ausgabe lädt. Deutschland wird abgelehnt, bis jemand danach fragt.

## So geht es
1. Im Menü unter **System** **Land** öffnen.
2. Der Bildschirm zeigt das gewählte Paket, oder nichts, wenn noch keines gewählt wurde.
3. `tr` eintragen und **Land wählen**.

`tr` noch einmal zu wählen fügt nur ein Konto, einen Satz, einen Befreiungscode oder einen Quellensteuer-Code hinzu, den das Paket seither bekommen hat. Ein Konto, das der Arbeitsbereich schon hat, wird nicht umbenannt. Die Befreiungscodes und die Quellensteuer-Anteile sind GİBs UBL-TR-Codeliste V1.43 vom 2026-07-27.
