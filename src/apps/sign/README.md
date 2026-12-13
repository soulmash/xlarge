# Signing a report

This binary is the screen where a person signs a laboratory report with a qualified electronic signature. The community `xlarge-server` binary does not build it and does not depend on it, so a community build has no qualified signature and no timestamp account.

The private key and the PIN stay on the signer's computer. The server prepares the PDF, asks the card to sign one digest, embeds the signature, and asks for one qualified timestamp. It stores a row of kind `qualified`: the file digest, the signer's national id, the issuer, the serial, and the time. The report shows that row in its marks slot.

The document's name is the report's number. This crate does not depend on the module that writes reports: it asks the platform's report port (`xlarge_platform::report_provider`, spec 207 step 1.6), which the server wires to that module when it mounts it. A build that mounts no such module has no report to sign, and the screen says the signature was not taken.

A qualified signature is this person's own. It is made with the card on this computer, and it stands in for a handwritten signature. The key does not come to the server.

The screen says the refusal in a sentence: no card answered, this person is not a signer for this document, the certificate has been revoked, revocation could not be checked, no timestamp provider answered, or there is no timestamp account.

The people who may sign are named with `qualified.name`. Nothing here seeds a national id.

The walk's helper speaks the local signer's pairing protocol on `127.0.0.1` only: pair, then the certificate, then the signature. Its pairing codes select fixture cards, and it confirms when the document has a name, because the walk cannot drive the signer's window. The timestamp stand-ins listen on localhost. They are not TürkTrust and not E-Tuğra. A walk may ask this helper, still on localhost only, to silence those stand-ins or to drop the timestamp account. The product signer has no such path.

The owner's note on this module is the product's module note. It is shown at the top of this module's screens.

Adobe Reader and Kamu SM İmzager, with a real card, are the owner's item. This build does not tick that walk, including where a provider's test certificate was not obtained.
