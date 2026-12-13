//! A JSON answer handed over in bounded chunks (spec 176).
//!
//! A list answer used to be built whole twice: once as a `serde_json::Value`,
//! then again as the one buffer `Json` wrote it into. The burst of lists is the
//! part of a workspace's peak that reaches the cap first, and most of what it
//! leaves behind is the allocator's pages, so the answer is now written through
//! one buffer of a fixed size and handed on as it fills.
//!
//! A list is still one page: [`crate::page::MAX_LIMIT`] rows. What this bounds
//! is the *copy* of that page on its way out, not the page itself. A result set
//! much larger than the chunk comes out in several chunks; no chunk is ever
//! larger than [`CHUNK`].

use std::io::{self, Write};

/// How much of an answer is held before it is handed on.
///
/// A page of two hundred rows is usually tens of kilobytes, and a page of the
/// ordinary fifty is smaller still. Small chunks keep the pages the allocator
/// holds after a burst of lists small too: a chunk is the unit it keeps.
pub const CHUNK: usize = 8 * 1024;

/// A writer that collects JSON into a fixed-size buffer and gives each full
/// buffer to `out`.
///
/// The bytes are the bytes `serde_json` writes: this changes how an answer is
/// carried, not what it says. `largest` is kept for the test that pins the
/// bound; a caller does not read it.
pub struct ChunkWriter<F> {
    buf: Vec<u8>,
    out: F,
    largest: usize,
}

impl<F> ChunkWriter<F>
where
    F: FnMut(&[u8]) -> io::Result<()>,
{
    pub fn new(out: F) -> Self {
        Self {
            buf: Vec::with_capacity(CHUNK),
            out,
            largest: 0,
        }
    }

    /// The largest chunk handed to `out` so far, in bytes.
    pub fn largest(&self) -> usize {
        self.largest
    }

    fn drain(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        self.largest = self.largest.max(self.buf.len());
        let handed = (self.out)(&self.buf);
        self.buf.clear();
        handed
    }

    /// Hand over what is left. The writer must not be used afterwards.
    pub fn finish(mut self) -> io::Result<()> {
        self.drain()
    }
}

impl<F> Write for ChunkWriter<F>
where
    F: FnMut(&[u8]) -> io::Result<()>,
{
    fn write(&mut self, mut data: &[u8]) -> io::Result<usize> {
        let whole = data.len();
        while !data.is_empty() {
            let room = CHUNK - self.buf.len();
            let take = room.min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() == CHUNK {
                self.drain()?;
            }
        }
        Ok(whole)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.drain()
    }
}

/// Clear the named keys, at any depth, in a value.
///
/// This is the hiding a read policy does (`taxNumber` set to null for a role
/// that may not see it). A list answer used to be this value; a streamed page
/// is the same value written as bytes, and the hiding has to be the same one.
pub(crate) fn hide_in_value(value: &mut serde_json::Value, fields: &[String]) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                if fields.contains(key) {
                    *inner = serde_json::Value::Null;
                } else {
                    hide_in_value(inner, fields);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                hide_in_value(item, fields);
            }
        }
        _ => {}
    }
}

/// Clear the named keys in JSON already written into `page`.
///
/// A page is one bounded buffer. Reading it back to hide a field does not
/// bring the result set into the process. `false` means the bytes were not
/// the JSON this process wrote; they are cleared so a page that could not be
/// hidden is not sent.
pub(crate) fn hide_keys(page: &mut Vec<u8>, fields: &[String]) -> bool {
    if fields.is_empty() {
        return true;
    }
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(page) else {
        page.clear();
        return false;
    };
    hide_in_value(&mut value, fields);
    page.clear();
    if serde_json::to_writer(&mut *page, &value).is_err() {
        page.clear();
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list answer is written in bounded chunks: the largest live chunk is a
    /// chunk of the answer, not the result set.
    ///
    /// Before spec 176 the answer was built as one `serde_json::Value` and then
    /// as one buffer the size of the whole answer. The rows below are several
    /// times the chunk, so what is held at once cannot be the result set.
    #[test]
    fn a_list_answer_is_written_in_bounded_chunks() {
        let rows: Vec<serde_json::Value> = (0..200)
            .map(|n| {
                serde_json::json!({
                    "id": format!("sample:{n:04}"),
                    "code": format!("S-{n:06}"),
                    "description": "a row of a list answer ".repeat(32),
                })
            })
            .collect();
        let answer = serde_json::json!({ "rows": rows, "nextCursor": serde_json::Value::Null });
        let whole = serde_json::to_vec(&answer).expect("the answer").len();
        assert!(
            whole > CHUNK * 2,
            "the test answer is {whole} bytes, not several chunks"
        );

        let mut chunks: Vec<Vec<u8>> = Vec::new();
        let mut writer = ChunkWriter::new(|chunk| {
            chunks.push(chunk.to_vec());
            Ok(())
        });
        serde_json::to_writer(&mut writer, &answer).expect("written");
        let largest = writer.largest();
        writer.finish().expect("finished");

        assert!(chunks.len() > 1, "the answer was handed over in one chunk");
        assert!(
            chunks.iter().all(|chunk| chunk.len() <= CHUNK),
            "a chunk was larger than {CHUNK} bytes"
        );
        assert!(
            largest <= CHUNK,
            "a live chunk was {largest} bytes, over the {CHUNK} byte bound"
        );
        assert!(
            largest < whole,
            "the largest live chunk was the whole {whole} byte answer"
        );
        assert_eq!(chunks.concat(), serde_json::to_vec(&answer).unwrap());
    }

    /// Bytes that arrive in pieces are carried through unchanged, and a piece
    /// larger than the chunk is split rather than buffered whole.
    #[test]
    fn a_chunk_is_never_larger_than_the_bound() {
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        let mut writer = ChunkWriter::new(|chunk| {
            chunks.push(chunk.to_vec());
            Ok(())
        });
        writer
            .write_all(&vec![b'x'; CHUNK * 2 + 7])
            .expect("written");
        writer.finish().expect("finished");
        assert_eq!(chunks.len(), 3);
        assert_eq!(
            chunks.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![CHUNK, CHUNK, 7]
        );
    }

    /// A field a role may not see is null in the page, including inside a row,
    /// and the rest of the row is still there.
    #[test]
    fn a_hidden_field_is_null_at_any_depth_of_the_page() {
        let mut page = serde_json::to_vec(&serde_json::json!({
            "rows": [{ "id": "1", "name": "Ayse Kaya", "taxNumber": "10000000146" }],
            "nextCursor": null,
        }))
        .expect("the page");
        assert!(hide_keys(&mut page, &["taxNumber".to_string()]));
        let parsed: serde_json::Value = serde_json::from_slice(&page).expect("still json");
        assert!(parsed["rows"][0]["taxNumber"].is_null(), "{parsed}");
        assert_eq!(parsed["rows"][0]["name"], "Ayse Kaya");
        assert_eq!(parsed["rows"][0]["id"], "1");
    }
}
