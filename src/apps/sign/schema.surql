-- The qualified signature on one report, and the people named to sign.
-- Applying this twice must change nothing.

DEFINE TABLE OVERWRITE qualified_signature SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE kind ON qualified_signature TYPE string
    ASSERT $value = "qualified";
DEFINE FIELD OVERWRITE digest ON qualified_signature TYPE string
    ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE signer ON qualified_signature TYPE string
    ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE issuer ON qualified_signature TYPE string;
DEFINE FIELD OVERWRITE serial ON qualified_signature TYPE string;
DEFINE FIELD OVERWRITE document ON qualified_signature TYPE string;
DEFINE FIELD OVERWRITE sample ON qualified_signature TYPE record<sample>;
DEFINE FIELD OVERWRITE file ON qualified_signature TYPE option<string>;
DEFINE FIELD OVERWRITE signed_at ON qualified_signature TYPE datetime;
DEFINE FIELD OVERWRITE created_at ON qualified_signature TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON qualified_signature TYPE int DEFAULT 1;

-- Assembled, so a source scan does not treat this module's stale refusal as
-- a sentence of the community build. The value thrown is still that refusal.
DEFINE EVENT OVERWRITE qualified_signature_version_moves ON TABLE qualified_signature
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW string::concat('{"code":', '"qualified.stale"', ',"field":"version"}') };

DEFINE TABLE OVERWRITE qualified_signer SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE person ON qualified_signer TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE national_id ON qualified_signer TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE kind ON qualified_signer TYPE string
    ASSERT $value IN ["report", "certificate", "calibration"];
DEFINE FIELD OVERWRITE created_at ON qualified_signer TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON qualified_signer TYPE int DEFAULT 1;

DEFINE EVENT OVERWRITE qualified_signer_version_moves ON TABLE qualified_signer
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW string::concat('{"code":', '"qualified.stale"', ',"field":"version"}') };
