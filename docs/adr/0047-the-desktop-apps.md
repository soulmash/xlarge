---
status: accepted
date: 2026-10-29
---

# 0047 — The desktop apps

**Amended** 2026-12-06: the desktop client is built on nsh with A2UI, no
wrapped web view (see the end).

## Context

ADR 0006 left desktop to Tauri, wrapping today's web client, once the web
product is whole (its 2026-10-02 amendment). ADR 0046
kept that line on 2026-10-28, when it made the mobile apps native.

The product now needs things a browser page cannot do alone. Spec 159 gives a
qualified signature to a report, a certificate of analysis and a calibration
certificate. Its signer is xlarge's own Rust program, a desktop helper that
talks to the card over PKCS#11, on localhost only, with the key on the card
and the PIN typed on the signer's own machine. The same desk has a scale and
a barcode reader on serial ports, and a printer. Installed separately, each
is another program to install, another version to keep level and another
sentence of advice for the customer.

It was decided on 2026-10-29 that the desktop client is one install,
and that the installer carries the signer, the devices and printing.

## Options

- **The browser alone, with a separate signer helper.** What spec 159 builds
  today. It keeps the desktop client at zero, but the customer installs and
  updates two programs, and a page still cannot reach a serial port.
- **Tauri, in Rust, wrapping today's web client, with the signer, the serial
  devices and printing in the same installer.** The client reuses the web
  client that already draws every surface, and the shell is made of the same
  Rust as the server and spec 159's signer. One install, one version, one
  updater.
- **A native desktop client, as the mobile apps are native (ADR 0046).** It
  would be a second renderer of the catalog, written for the desktop, and the
  qualified signature and the devices would still be local programs beside
  it. It adds a screen to write and keep for every surface before it is the
  client people use.
- **Electron.** It wraps the same web client, but brings a second browser
  runtime and a second update path for a client whose web side already exists.

No build was measured for this decision. The Tauri version, its bundler and
its updater are read, with their notes, when the spec is written; this ADR
rests on the shape, not on a version's behaviour.

## Decision

Accepted 2026-10-29.

The desktop clients are Tauri, written in Rust, wrapping today's web client.
The same installer carries spec 159's Rust local signer (PKCS#11), the serial
devices (scale and barcode) and printing: one install for the customer.

Windows ships two packages from the one build: an MSI, silent, for Intune and
GPO, and an NSIS exe, per-user, needing no administrator. Updates come through
Tauri's signed updater. The Windows build is signed with Authenticode, with a
cloud-HSM OV certificate the owner buys later. macOS is signed and notarized
with the existing Apple account.

Mobile stays native (ADR 0046). Nothing here moves to Flutter.

A spec is written when the desktop work starts. This decision adds no code.

## Consequences

**What the signer must promise.** It is spec 159's program, unchanged in what
it guarantees: the card is driven over PKCS#11; the channel is localhost only;
the page's origin is checked; the pairing is once per session; the key never
leaves the card; the PIN never reaches the server or the log; the helper shows
the document's name and waits for the person; the tests drive a card with
SoftHSM in CI, and the negative cases stay negative. Because it now travels
inside the desktop installer, the installer's signature is what tells the
customer the signer is ours. A desktop build whose signer is not the signed one
is not a build to ship.

**What the web client must promise.** It stays the client the desktop wraps,
bundled inside the shell and never loaded from the site, built with its
server's address (`VITE_DOOR`), its session a bearer it keeps, every call
through `door.ts` (ADR 0006's 2026-10-07 amendment). It draws every surface it
draws in a browser; the shell adds no screen of its own and no second copy of a
module's screen. It keeps its browser path: the same client opens at a desk
without the shell. A screen that needs the card, a serial device or a printer
asks the shell over the same local channel as the signer, with the same origin
check; the page never opens the port and never confirms for the person. The
server is chosen at first start, the hosted service or the customer's own
address and key, as ADR 0006 said.

**What the installer must promise.** One install for the customer: the client
and the desktop pieces above. On Windows, the MSI installs silently under Intune
or GPO and the NSIS exe installs per user without an administrator. The updater
is Tauri's signed one; an update that does not verify is not applied. On macOS,
the app is signed and notarized.

**Owner items.** The Windows code-signing certificate is the one to buy: an OV
certificate on a cloud HSM, used for Authenticode. It is the owner's, bought
later; spec 159 already says nothing reaches a laboratory before it exists, and
the same holds for the Windows desktop installer. Apple signing and
notarization use the account the company already has, so there is nothing new
to buy there.

**What waits.** The desktop work itself: a spec first, then code. This ADR adds
no client.

## What would reopen this

- The maintainer asks.
- When the spec measures it, the web client cannot be bundled and wrapped on a
  supported Windows or macOS version, or a desktop screen cannot be drawn from
  it and the web client must grow a desktop-only path.
- Tauri's bundler or updater cannot produce the two Windows packages, or cannot
  verify a cloud-HSM Authenticode signature, as measured at the spec's start.
- A serial device or a printer cannot be reached through the shell with the
  same origin check and pairing the signer uses.
- A native desktop renderer, measured the way spec 155 measured the mobile
  ones, draws the whole catalog and beats the wrapped web client enough to pay
  for writing and keeping a second renderer.
- The Windows certificate is not bought and a laboratory needs Windows: then
  Windows waits, and the rest of this decision stands.

## Amended 2026-12-06: the desktop client is built on nsh

The company's stack decision of 2026-12-06: every native client, on the phone
and on the desk, is built on nsh and draws the server's A2UI screens with
a2ui-nsh. None is a wrapped web view.

- **Superseded:** "Tauri, in Rust, wrapping today's web client". The desktop
  client is the nsh client of
  spec 214 (one app on nsh that connects to any xlarge server), which is still a draft
  and names macOS, Windows and Linux beside the phones. The web client stays
  what a browser opens; no shell wraps it.
- **Kept:** one install for the customer, carrying spec 159's signer, the serial
  devices and printing (spec 214 suggests them as Rust crates inside the same
  app); the signer's promises; the two Windows packages, the signed updates,
  and the owner's code-signing certificate.
- Mobile: [ADR 0046](0046-the-mobile-apps.md) carries the same amendment.
