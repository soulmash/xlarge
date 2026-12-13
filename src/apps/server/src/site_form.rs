//! The public site's one multipart form (gap B28): a job application with a
//! CV. The rest of the site's forms are `application/x-www-form-urlencoded`
//! and are read by axum's `Form`; a file needs `multipart/form-data`, and
//! axum's extractor for it is behind a feature that brings a crate this tree
//! does not carry. This parser is small on purpose: the first
//! `--boundary` to the closing one, headers, content, and the file's own
//! bytes. Nothing here decodes or interprets the content.
//!
//! The body is already held in memory by the caller and is limited there, so
//! a hostile request is refused before this sees it.

use std::collections::HashMap;

/// One part of a multipart body. `filename` is set on the file a person
/// chose; a text field has none.
pub struct Part {
    pub name: String,
    pub filename: Option<String>,
    pub bytes: Vec<u8>,
}

/// The fields of a multipart body, in order. `None` when the content type is
/// not multipart or the body stops before its closing boundary.
pub fn parse(content_type: &str, body: &[u8]) -> Option<Vec<Part>> {
    let boundary = boundary(content_type)?;
    if boundary.is_empty() || boundary.len() > 200 {
        return None;
    }
    let mut delimiter = b"--".to_vec();
    delimiter.extend_from_slice(boundary.as_bytes());
    let mut parts = Vec::new();
    let mut at = find(body, &delimiter)? + delimiter.len();
    loop {
        // After a boundary: "--" closes, CRLF opens the next part's headers.
        if body.get(at..at + 2)? == b"--" {
            return Some(parts);
        }
        if body.get(at..at + 2) == Some(b"\r\n") {
            at += 2;
        }
        let headers_end = find(&body[at..], b"\r\n\r\n")? + at;
        let headers = String::from_utf8_lossy(&body[at..headers_end]);
        let start = headers_end + 4;
        let mut next = b"\r\n--".to_vec();
        next.extend_from_slice(boundary.as_bytes());
        let end = find(&body[start..], &next)? + start;
        let part = part_of(&headers, body[start..end].to_vec())?;
        if part.is_some() {
            parts.push(part?);
        }
        if parts.len() > 20 {
            return None;
        }
        // Past the CRLF and the boundary itself, so the next loop reads what
        // follows this boundary: "--" closes, anything else is a part.
        at = end + 2 + delimiter.len();
    }
}

/// `boundary=...`, with the quotes a browser may put around it.
fn boundary(content_type: &str) -> Option<String> {
    content_type.split(';').find_map(|piece| {
        let value = piece.trim().strip_prefix("boundary=")?;
        Some(value.trim_matches('"').to_string())
    })
}

/// One part, when its disposition names a field. A part with no name is
/// skipped (`Some(None)`); a malformed disposition refuses the body.
fn part_of(headers: &str, bytes: Vec<u8>) -> Option<Option<Part>> {
    let mut name = None;
    let mut filename = None;
    for line in headers.split("\r\n") {
        let (head, value) = line.split_once(':')?;
        let value = value.trim();
        if head.trim().eq_ignore_ascii_case("content-disposition") {
            for piece in value.split(';').map(str::trim) {
                if let Some(found) = piece.strip_prefix("name=") {
                    name = Some(unquote(found));
                } else if let Some(found) = piece.strip_prefix("filename=") {
                    filename = Some(unquote(found));
                }
            }
        }
    }
    let Some(name) = name else {
        return Some(None);
    };
    Some(Some(Part {
        name,
        filename: filename.filter(|name| !name.is_empty()),
        bytes,
    }))
}

fn unquote(text: &str) -> String {
    text.trim().trim_matches('"').to_string()
}

/// Where these bytes first appear. `windows` is enough: a body is one part
/// at a time and this is not a search over a table.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Fields as the site's handlers read them, the last of a name winning.
pub fn fields(parts: &[Part]) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    for part in parts {
        if part.filename.is_none() {
            fields.insert(
                part.name.clone(),
                String::from_utf8_lossy(&part.bytes).to_string(),
            );
        }
    }
    fields
}

/// The file a person chose, by the field it arrived in.
pub fn file<'a>(parts: &'a [Part], name: &str) -> Option<&'a Part> {
    parts
        .iter()
        .find(|part| part.name == name && part.filename.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> (String, Vec<u8>) {
        let boundary = "XyZ123";
        let mut body = Vec::new();
        for (name, value) in [("name", "Ada Glass"), ("email", "ada@example.com")] {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"cv\"; filename=\"cv.pdf\"\r\nContent-Type: application/pdf\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(b"%PDF-1.7\nnot really a pdf but enough bytes");
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        (format!("multipart/form-data; boundary={boundary}"), body)
    }

    #[test]
    fn a_name_an_address_and_a_file_arrive_whole() {
        let (content_type, body) = body();
        let parts = parse(&content_type, &body).expect("a multipart body");
        let fields = fields(&parts);
        assert_eq!(fields.get("name").map(String::as_str), Some("Ada Glass"));
        assert_eq!(
            fields.get("email").map(String::as_str),
            Some("ada@example.com")
        );
        let cv = file(&parts, "cv").expect("the file");
        assert_eq!(cv.filename.as_deref(), Some("cv.pdf"));
        assert!(cv.bytes.starts_with(b"%PDF-1.7"));
        assert!(cv.bytes.ends_with(b"enough bytes"));
    }

    #[test]
    fn a_body_with_no_closing_boundary_or_no_boundary_is_not_a_form() {
        let (_, first) = body();
        assert!(parse("text/plain", &first).is_none());
        assert!(parse("multipart/form-data; boundary=XyZ123", b"nothing").is_none());
        let (content_type, mut cut) = body();
        cut.truncate(cut.len() - 25);
        assert!(parse(&content_type, &cut).is_none());
    }

    #[test]
    fn a_quoted_boundary_is_read() {
        let (content_type, body) = body();
        let quoted = content_type.replace("boundary=XyZ123", "boundary=\"XyZ123\"");
        let parts = parse(&quoted, &body).expect("a quoted boundary");
        assert!(
            file(&parts, "cv")
                .expect("the file")
                .bytes
                .starts_with(b"%PDF-")
        );
    }
}
