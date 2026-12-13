# The mail add-in (spec 192, group E)

A person reading a mail in Outlook or Gmail looks its sender up as a partner,
and logs the mail on that partner's card. The add-in is a thin client of two
actions on the workspace's own door; it holds no provider key and copies no
mail body.

## The calls

Both are `POST /api/v1/action` on the workspace's address, with the session
bearer token the add-in was handed (`Authorization: Bearer <token>`), a
`surfaceId` of `partners.list`, and the action's own context:

```json
{ "surfaceId": "partners.list", "action": "partners.by_email",
  "context": { "email": "ada@acme.example" } }
```

```json
{ "surfaceId": "partners.list", "action": "communication.log_mail",
  "context": { "partner": "<partner id>", "subject": "Your order",
               "from": "ada@acme.example", "receivedAt": "2026-11-16T09:00:00Z",
               "note": "asked about the delivery" } }
```

`partners.by_email` answers `{ email, found, partner: { id, name, kind, city } }`.
A miss is `found: false`, not an error. `communication.log_mail` answers the
logged mail with its partner's name, and `communication.partner_mails` reads
them back for a card.

## The files

- `outlook-manifest.xml` — Outlook's manifest, with `erp.example` to be
  replaced by the workspace's own address.
- Gmail's add-in is an Apps Script card; it calls the same two actions and
  needs no second manifest. Its card shows the look-up's answer and a "Log on
  this partner" button.

## Framing

The door serves every HTML answer with a Content-Security-Policy whose
`frame-ancestors` is `'none'`, and `X-Frame-Options: DENY`, except under
`/addin/`: a task pane is drawn inside the mail host, so that path names only
`https://outlook.office.com`, `https://outlook.office365.com`,
`https://outlook.live.com` and `https://outlook-sdf.office.com` and sends no
`X-Frame-Options` (the header cannot name an allowed origin). The pane's
scripts are its own origin's and Office.js from
`https://appsforoffice.microsoft.com` (load
`https://appsforoffice.microsoft.com/lib/1/hosted/office.js`), and no
inline script runs; the whole policy is in `docs/platform-auth.md`. The manifest
names `/addin/taskpane.html`, so keep the pane under `/addin/`; any other path
is framed by nobody. Gmail's Apps Script card is drawn by Google on its own
origin and does not frame this door. A pane served from another address must be
added to `mail_frame_ancestors!` in `src/door/src/http.rs` deliberately, not by
widening the whole site.

## What it never does

No mail body is uploaded, no outside service is called, and a sender who is
not a partner is shown as a miss with the option to open the partner list.
