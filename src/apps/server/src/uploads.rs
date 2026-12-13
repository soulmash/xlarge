//! What a workspace keeps as a file, read from the file itself (spec 021).
//!
//! A document, a logo, a spreadsheet to import: PDF, Office, a picture,
//! text, or a video. What it is comes from its first bytes — never from
//! the name's ending or the type the browser claims — so a page or an SVG sent
//! as a picture, as text, or as a video, is refused before a byte is kept: a
//! file the browser could run as a page would run on the product's own origin
//! (2026-10-03). An ordinary file is handed back as a
//! download, never shown in place (`xlarge_door::http::download`). A PDF or a
//! video is played in place only on the media route, with the type recorded
//! here and `nosniff` (spec 168).
//!
//! The largest upload is the operator's to set (`XLARGE_LARGEST_UPLOAD_MB`),
//! 25 MB when they do not, and so is whether a server takes uploads at all
//! (`XLARGE_UPLOADS=off`): the public demo takes none, so nobody can put a
//! file on the company's server, fill its disk or have it host what it should
//! not, and nothing of a visitor's comes home with a backup (the Yerly Tech
//! session, 2026-10-03). Off, an upload is refused before a byte is kept and
//! every screen's file box says so instead of asking for one.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use xlarge_door::Arrived;
use xlarge_platform::error::{AppError, Result};

const MB: usize = 1024 * 1024;

static LARGEST: AtomicUsize = AtomicUsize::new(xlarge_door::http::MOST_BYTES);
/// Video, beside the ordinary limit. Zero turns video uploads off.
static LARGEST_MEDIA: AtomicUsize = AtomicUsize::new(MEDIA_MB * MB);
static OPEN: AtomicBool = AtomicBool::new(true);

/// The media limit when nobody sets `XLARGE_LARGEST_MEDIA_MB`, in MB. The
/// route holds the body in memory, so the default is deliberately small; an
/// operator raises it explicitly when the machine can hold the longer film.
pub const MEDIA_MB: usize = 64;

/// Whether this process takes uploads.
pub fn open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Set once at start, from `XLARGE_UPLOADS`.
pub fn set_open(open: bool) {
    OPEN.store(open, Ordering::Relaxed);
}

/// Whether a spreadsheet may be loaded: a file chosen or rows pasted are an
/// upload too, and a server that takes none takes neither (spec 028: a bank
/// statement on the public demo).
pub fn import_allowed(open: bool) -> Result<()> {
    if open {
        Ok(())
    } else {
        Err(AppError::new("files.uploads_off"))
    }
}

/// The guard that asks it, before an import keeps anything.
pub fn import_guard() -> xlarge_platform::registry::HookDef {
    xlarge_platform::registry::HookDef {
        name: "imports.refused_where_uploads_are_off",
        action: "imports.start",
        when: xlarge_platform::registry::When::Guard,
        summary: "A spreadsheet loaded or pasted is an upload, refused where uploads are off",
        handler: |_, _, _| Box::pin(async { import_allowed(open()) }),
    }
}

/// What an upload is recorded as on a server that takes them, or the refusal
/// of one that does not — asked before a byte is kept.
pub fn rule(arrived: &Arrived<'_>, open: bool) -> Result<String> {
    if !open {
        return Err(AppError::new("files.uploads_off"));
    }
    kind_of(arrived)
}

/// A screen as a server that takes no uploads draws it: each file box is a
/// line saying files are not uploaded here.
pub fn without_uploads(mut def: xlarge_catalog::SurfaceDef) -> xlarge_catalog::SurfaceDef {
    for component in &mut def.components {
        let is_file = component.component_type == "Field"
            && component
                .properties
                .get("input")
                .and_then(|input| input.as_str())
                == Some("file");
        if is_file {
            component.component_type = "Text".into();
            let mut said = toml::Table::new();
            said.insert(
                "code".into(),
                toml::Value::String("files.uploads_off".into()),
            );
            component.properties = said;
        }
    }
    def
}

/// The largest upload this process takes, in bytes.
pub fn largest() -> usize {
    LARGEST.load(Ordering::Relaxed)
}

/// Set once at start, before the door is built: its body limit is read from
/// here.
pub fn set_largest(megabytes: usize) {
    LARGEST.store(megabytes.max(1) * MB, Ordering::Relaxed);
}

/// The largest video this process takes, in bytes. Zero means a video upload
/// is refused as `files.media_off` and the ordinary limit is left alone.
pub fn largest_media() -> usize {
    LARGEST_MEDIA.load(Ordering::Relaxed)
}

/// Set once at start, from `XLARGE_LARGEST_MEDIA_MB`. Zero is off, not one.
pub fn set_largest_media(megabytes: usize) {
    LARGEST_MEDIA.store(megabytes.saturating_mul(MB), Ordering::Relaxed);
}

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";
const OLD_OFFICE: [&str; 3] = [
    "application/msword",
    "application/vnd.ms-excel",
    "application/vnd.ms-powerpoint",
];
const TEXTS: [&str; 4] = [
    "text/csv",
    "text/tab-separated-values",
    "text/markdown",
    "application/json",
];

fn has(head: &[u8], needle: &[u8]) -> bool {
    head.windows(needle.len()).any(|window| window == needle)
}

/// Text, lowercased, without a byte-order mark or the space before it.
fn opening(head: &[u8]) -> Option<String> {
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    if head.contains(&0) {
        return None;
    }
    // A head cut through a letter is still text: the cut is at the end.
    let text = match std::str::from_utf8(head) {
        Ok(text) => text,
        Err(err) if err.error_len().is_none() => {
            std::str::from_utf8(&head[..err.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    Some(text.trim_start().to_lowercase())
}

/// Markup a browser would draw or run: the WHATWG sniffing standard's HTML
/// openings, and SVG with or without the XML line before it.
fn is_markup(text: &str) -> bool {
    const PAGE: [&str; 17] = [
        "<!doctype html",
        "<html",
        "<head",
        "<script",
        "<iframe",
        "<h1",
        "<div",
        "<font",
        "<table",
        "<a ",
        "<style",
        "<title",
        "<b>",
        "<body",
        "<br",
        "<p>",
        "<!--",
    ];
    PAGE.iter().any(|start| text.starts_with(start))
        || text.contains("<svg")
        || text.contains("<script")
        || (text.starts_with('<') && (text.contains("xhtml") || text.contains("<html")))
}

/// What a file is, from its first bytes, if it is one a workspace keeps.
pub fn kind_of(arrived: &Arrived<'_>) -> Result<String> {
    let head = arrived.head;
    let claimed = arrived
        .content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let refused = || AppError::new("files.type_not_allowed");
    let found = if head.starts_with(b"%PDF-") {
        "application/pdf".to_string()
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png".to_string()
    } else if head.starts_with(b"\xFF\xD8\xFF") {
        "image/jpeg".to_string()
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        "image/gif".to_string()
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        "image/webp".to_string()
    } else if head.starts_with(b"PK\x03\x04") {
        // An Office file is a zip whose first entries say what it is.
        if has(head, b"mimetypeapplication/vnd.oasis.opendocument.") {
            let start = head
                .windows(8)
                .position(|window| window == b"mimetype")
                .map_or(0, |at| at + 8);
            // The type is stored as the entry's whole content, so it ends where
            // the next entry's header begins.
            let rest = &head[start..];
            let end = rest
                .windows(4)
                .position(|window| window == b"PK\x03\x04")
                .unwrap_or(rest.len())
                .min(
                    rest.iter()
                        .position(|b| !(b.is_ascii_alphanumeric() || b"./-+".contains(b)))
                        .unwrap_or(rest.len()),
                )
                + start;
            String::from_utf8_lossy(&head[start..end]).into_owned()
        } else if has(head, b"word/") {
            DOCX.to_string()
        } else if has(head, b"xl/") {
            XLSX.to_string()
        } else if has(head, b"ppt/") {
            PPTX.to_string()
        } else if [DOCX, XLSX, PPTX].contains(&claimed.as_str())
            && has(head, b"[Content_Types].xml")
        {
            claimed.clone()
        } else {
            return Err(refused());
        }
    } else if head.starts_with(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        // The Office files before 2007, which say no more about themselves.
        if OLD_OFFICE.contains(&claimed.as_str()) {
            claimed.clone()
        } else {
            return Err(refused());
        }
    } else if head.len() >= 12 && &head[4..8] == b"ftyp" {
        "video/mp4".to_string()
    } else if head.starts_with(b"\x1A\x45\xDF\xA3") && has(head, b"webm") {
        "video/webm".to_string()
    } else if let Some(text) = opening(head) {
        if is_markup(&text) {
            return Err(refused());
        }
        if text.starts_with("<?xml") || text.starts_with('<') {
            "application/xml".to_string()
        } else if TEXTS.contains(&claimed.as_str()) {
            claimed.clone()
        } else {
            "text/plain".to_string()
        }
    } else {
        return Err(refused());
    };
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::kind_of;
    use xlarge_door::Arrived;

    fn kind(bytes: &[u8], claimed: &str) -> Result<String, String> {
        kind_of(&Arrived {
            name: "file",
            content_type: claimed,
            head: bytes,
            size: bytes.len(),
            about: None,
        })
        .map_err(|err| err.code)
    }

    /// A file is what its bytes say, whatever its name or the browser claims;
    /// a page or an SVG is refused however it is dressed.
    #[test]
    fn a_file_is_what_its_first_bytes_say() {
        assert_eq!(
            kind(b"%PDF-1.7\n...", "image/png").as_deref(),
            Ok("application/pdf")
        );
        assert_eq!(
            kind(b"\x89PNG\r\n\x1a\n....", "application/pdf").as_deref(),
            Ok("image/png")
        );
        assert_eq!(kind(b"\xFF\xD8\xFF\xE0", "").as_deref(), Ok("image/jpeg"));
        assert_eq!(
            kind(
                b"PK\x03\x04....[Content_Types].xml....xl/workbook.xml",
                "application/octet-stream"
            )
            .as_deref(),
            Ok(super::XLSX)
        );
        assert_eq!(
            kind(
                b"PK\x03\x04....mimetypeapplication/vnd.oasis.opendocument.textPK\x03\x04",
                ""
            )
            .as_deref(),
            Ok("application/vnd.oasis.opendocument.text")
        );
        assert_eq!(
            kind(b"PK\x03\x04....photos/a.jpg", "application/zip"),
            Err("files.type_not_allowed".into())
        );
        assert_eq!(
            kind(b"name,qty\nacid,2\n", "text/csv").as_deref(),
            Ok("text/csv")
        );
        assert_eq!(
            kind(b"just words", "application/pdf").as_deref(),
            Ok("text/plain")
        );
        // turkish-on-purpose: letters of two bytes each are still text, which
        // is what this measures.
        assert_eq!(
            kind("Türkçe yazı".as_bytes(), "").as_deref(),
            Ok("text/plain")
        );
        assert_eq!(
            kind(b"<?xml version=\"1.0\"?><Invoice/>", "text/xml").as_deref(),
            Ok("application/xml")
        );
        for page in [
            &b"<!DOCTYPE html><html><script>alert(1)</script>"[..],
            b"  <html><body>hi</body></html>",
            b"\xEF\xBB\xBF<script>alert(1)</script>",
            b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            b"<svg onload=\"alert(1)\"/>",
        ] {
            assert_eq!(
                kind(page, "image/png"),
                Err("files.type_not_allowed".into()),
                "{page:?}"
            );
            assert_eq!(
                kind(page, "text/plain"),
                Err("files.type_not_allowed".into()),
                "{page:?}"
            );
        }
        assert_eq!(
            kind(b"\x00\x01\x02binary", "application/octet-stream"),
            Err("files.type_not_allowed".into())
        );
        // A video is what its first bytes say (spec 168). A page that claims
        // to be one is still a page, and a Matroska file is not WebM.
        assert_eq!(
            kind(b"\x00\x00\x00\x18ftypisom", "text/plain").as_deref(),
            Ok("video/mp4")
        );
        assert_eq!(
            kind(b"\x1A\x45\xDF\xA3webm", "application/octet-stream").as_deref(),
            Ok("video/webm")
        );
        assert_eq!(
            kind(b"\x1A\x45\xDF\xA3\x00matroska", "video/webm"),
            Err("files.type_not_allowed".into())
        );
        assert_eq!(
            kind(b"<!DOCTYPE html><script>alert(1)</script>", "video/mp4"),
            Err("files.type_not_allowed".into())
        );
        // The two limits are constants of their own. A test does not change
        // the process-wide one, so another test running beside it still sees
        // the ordinary 25 MB.
        // The video route holds the body in memory, so its default is kept
        // small; an operator raises it deliberately with the setting.
        assert_eq!(super::MEDIA_MB, 64);
        assert_eq!(super::largest(), xlarge_door::http::MOST_BYTES);
        assert_eq!(super::largest_media(), super::MEDIA_MB * 1024 * 1024);
    }

    /// A server that takes no uploads refuses every one, a PDF included, and
    /// its screens say so where a file box would be — still screens the
    /// catalog accepts (2026-10-03).
    #[test]
    fn a_server_that_takes_no_uploads_says_so() {
        let pdf = Arrived {
            name: "report.pdf",
            content_type: "application/pdf",
            head: b"%PDF-1.7",
            size: 8,
            about: None,
        };
        assert_eq!(
            super::rule(&pdf, true).map_err(|err| err.code),
            Ok("application/pdf".to_string())
        );
        assert_eq!(
            super::import_allowed(false).map_err(|err| err.code),
            Err("files.uploads_off".to_string()),
            "a spreadsheet is an upload too"
        );
        assert!(super::import_allowed(true).is_ok());
        // And it stands in front of every import this build has.
        let registry = crate::modules::registry().expect("a registry");
        assert!(
            registry
                .hooks()
                .any(|hook| hook.name == "imports.refused_where_uploads_are_off"
                    && hook.action == "imports.start"),
            "the import is guarded"
        );
        assert_eq!(
            super::rule(&pdf, false).map_err(|err| err.code),
            Err("files.uploads_off".to_string())
        );
        let mut boxes = 0;
        for (name, text) in crate::modules::surfaces() {
            let def = xlarge_catalog::SurfaceDef::parse(text).expect("a screen");
            let had = def
                .components
                .iter()
                .filter(|c| c.properties.get("input").and_then(|i| i.as_str()) == Some("file"))
                .count();
            boxes += had;
            let closed = super::without_uploads(def);
            assert!(
                closed.components.iter().all(|c| c
                    .properties
                    .get("input")
                    .and_then(|i| i.as_str())
                    != Some("file")),
                "{name} still asks for a file"
            );
            let said = closed
                .components
                .iter()
                .filter(|c| {
                    c.properties.get("code").and_then(|v| v.as_str()) == Some("files.uploads_off")
                })
                .count();
            assert_eq!(said, had, "{name}");
            closed
                .validate()
                .unwrap_or_else(|err| panic!("{name} without uploads is not a screen: {err}"));
        }
        assert!(
            boxes >= 3,
            "the logo, a document and its new version at least"
        );
    }

    /// The answer is the same when it is asked again with its own answer as
    /// the claim, as `files.attach` asks it (spec 012).
    #[test]
    fn the_same_bytes_are_recorded_the_same_way_twice() {
        for (bytes, claimed) in [
            (&b"%PDF-1.4"[..], "application/octet-stream"),
            (b"PK\x03\x04[Content_Types].xml", super::DOCX),
            (
                b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1....",
                "application/msword",
            ),
            (b"a,b\n1,2", "text/csv"),
            (b"<?xml version=\"1.0\"?><a/>", "application/xml"),
        ] {
            let first = kind(bytes, claimed).expect("kept");
            assert_eq!(kind(bytes, &first).expect("kept again"), first);
        }
    }
}
