+++
id = "identity.ldap"
module = "identity"
lang = "de"
title = "Anmeldung über ein Verzeichnis"
screens = ["identity.ldap", "auth.sign-in"]
asks = ["mit active directory anmelden", "ldap verbinden", "verzeichnisgruppe einer rolle zuordnen"]
+++
Die Inhaberschaft verbindet das LDAP- oder Active-Directory-Verzeichnis des Arbeitsbereichs. Danach melden sich Personen mit dem Passwort an, das das Verzeichnis führt. Beim ersten Mal wird hier ein Konto geöffnet. Eine Gruppe wird einer Rolle zugeordnet. Gespeichert wird nur der Name der Person im Verzeichnis.

## So geht's
1. Öffnen Sie **Anmeldung über ein Verzeichnis** unter **System**.
2. Tragen Sie die Adresse des Verzeichnisses ein (`ldaps://directory.acme.example`). Schreiben Sie kein Passwort in die Adresse.
3. Wählen Sie **Suchen, dann anmelden** und tragen Sie die Suchbasis, einen Filter mit `{email}`, das Dienstkonto und sein Passwort ein. Oder wählen Sie **Über den Namen der Person** und einen Namen mit `{email}`, zum Beispiel `uid={email},ou=people,dc=acme,dc=example`.
4. Ordnen Sie jede Gruppe einer Rolle zu und drücken Sie **Gruppe zuordnen**. Wer in keiner ist, wird Mitarbeiter. Die letzte Inhaberschaft bleibt Inhaberschaft.

## Gut zu wissen
- Ein Passwort, das das Verzeichnis ablehnt, probiert danach das hier gespeicherte. Antwortet das Verzeichnis nicht, ist das ein klarer Fehler. Wer nicht im Verzeichnis steht, kann sich trotzdem anmelden.
- Das Dienstpasswort wird versiegelt und nie wieder gezeigt. Leer lassen behält das gespeicherte. Eine Herausgabe trägt es nicht.
- Gespeichert wird nur der Name der Person im Verzeichnis: nicht das Passwort und nicht die Gruppen.
- Wer einen Code aus einer App nutzt, wird weiter danach gefragt.
- Wird ein Konto gelöscht, geht der Verzeichnisname mit.
