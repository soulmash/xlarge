+++
id = "identity.single_sign_on"
module = "identity"
lang = "en"
title = "Single sign-on with a company account"
screens = ["identity.single-sign-on", "auth.sign-in"]
asks = ["sign in with google workspace", "connect microsoft entra id", "single sign-on", "let people sign in with their company account", "where is the return address for the provider"]
+++
The owner connects the workspace's OpenID Connect provider (Google Workspace, Microsoft Entra ID, Keycloak or another); its people then sign in with their company account from the sign-in screen.

## How to
1. Open **Single sign-on** under **System**. Copy the **Return address** shown there.
2. At the provider, register a web application with that return address. The provider gives you a client ID and a client secret.
3. Back here, enter the provider's address (its issuer, such as `https://accounts.google.com`), the client ID and secret, a name for the button and your e-mail domains (`acme.com`), and press **Connect**. The screen shows what the provider published.
4. Invite people as usual from **People**. On the sign-in screen they press **Continue with** your button's name.

## Good to know
- Only people already invited here can sign in this way, and only with an address at one of the domains you listed; nobody is created by signing in.
- An invited person finishes joining with their first single sign-on, without a code.
- The first sign-in ties the account to the person at the provider; an address later given to somebody else there does not open it.
- Somebody who uses a code from an app is still asked for it.
- Passwords and mailed codes keep working, so a provider that is down never locks you out.
- The secret is never shown again. To change the button's name or the domains, fill the form again and leave the secret empty.
- Microsoft Entra ID says an address is verified in its own claim: in the app registration, add the optional claims `email` and `xms_edov`, and verify your domain there.
- The server needs a sealing key and its own public address; without them the screen says so.
