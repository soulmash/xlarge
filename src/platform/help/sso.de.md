+++
id = "identity.single_sign_on"
module = "identity"
lang = "de"
title = "Single Sign-on mit dem Firmenkonto"
screens = ["identity.single-sign-on", "auth.sign-in"]
asks = ["mit google workspace anmelden", "microsoft entra id verbinden", "single sign-on", "sso", "mit dem firmenkonto anmelden lassen", "wo ist die rücksprungadresse für den anbieter"]
+++
Der Inhaber verbindet den OpenID-Connect-Anbieter des Arbeitsbereichs (Google Workspace, Microsoft Entra ID, Keycloak oder einen anderen); seine Leute melden sich dann auf der Anmeldeseite mit ihrem Firmenkonto an.

## So geht es
1. Öffnen Sie **Single Sign-on** unter **System**. Kopieren Sie die dort gezeigte **Rücksprungadresse**.
2. Registrieren Sie beim Anbieter eine Webanwendung mit dieser Rücksprungadresse. Der Anbieter gibt Ihnen eine Client-ID und ein Client-Geheimnis.
3. Tragen Sie hier die Adresse des Anbieters (seinen Issuer, etwa `https://accounts.google.com`), Client-ID und Geheimnis, einen Namen für die Schaltfläche und Ihre E-Mail-Domains (`acme.de`) ein und drücken Sie **Verbinden**. Die Seite zeigt, was der Anbieter veröffentlicht hat.
4. Laden Sie Personen wie gewohnt unter **Personen** ein. Auf der Anmeldeseite drücken sie **Weiter mit** und den Namen Ihrer Schaltfläche.

## Gut zu wissen
- So melden sich nur bereits hierher Eingeladene an, und nur mit einer Adresse aus einer der angegebenen Domains; durch die Anmeldung wird niemand angelegt.
- Eine eingeladene Person schließt den Beitritt mit ihrer ersten Anmeldung ab, ohne Code.
- Die erste Anmeldung bindet das Konto an die Person beim Anbieter; eine Adresse, die dort später jemand anderes erhält, öffnet es nicht.
- Wer einen Code aus einer App nutzt, wird weiterhin danach gefragt.
- Passwörter und Codes per E-Mail funktionieren weiter; ein ausgefallener Anbieter sperrt Sie nie aus.
- Das Geheimnis wird nie wieder angezeigt. Um den Namen der Schaltfläche oder die Domains zu ändern, füllen Sie das Formular erneut aus und lassen das Geheimnis leer.
- Microsoft Entra ID meldet eine bestätigte Adresse mit einem eigenen Claim: Fügen Sie in der App-Registrierung die optionalen Claims `email` und `xms_edov` hinzu und bestätigen Sie dort Ihre Domain.
- Der Server braucht einen Siegelschlüssel und seine eigene öffentliche Adresse; fehlen sie, sagt die Seite es.
