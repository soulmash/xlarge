+++
id = "mail.server"
module = "mail"
lang = "en"
title = "Your own mail server"
screens = ["mail.server"]
asks = ["set up smtp", "use our own mail server", "mails are not going out", "send a test mail", "which port for smtp", "change the smtp password"]
+++
On a server of your own, the owner enters the mail server the workspace's mail goes through: reports to customers, sign-in codes and invitations. On the hosted service the service's own mail server is used, and none is entered here.

## How to do it
1. In the menu, under **System**, open **Mail server**.
2. Type the server's name only, for example `smtp.acme.example`, and its **Port**: usually 587 with **STARTTLS**, or 465 with **TLS from the start**.
3. Type the **Account** and its **Password**, and the address mail **comes from**. Press **Save**.
4. Press **Send me a test mail**. It goes to your own address and the screen says what the mail server answered.

## Good to know
- The password is kept sealed and is never shown again; the screen only says one is kept. Leave the box empty to keep it, or type a new one to replace it.
- Gmail and Outlook sign in with a sealed refresh token instead of a password. The access token is renewed before it expires. A grant the provider has revoked is a clear error, and the owner enters a new refresh token. Leave the client secret and the refresh token empty together to keep the grant.
- **None** as the encryption is only for a relay on your own network that asks for no account: a password never crosses the network unencrypted.
- If whoever runs the server set a mail server in its settings, that one carries every mail, and the screen says so.
- A refused password is said at once by the test mail. Mails waiting meanwhile are tried again; correct the account and they go.
