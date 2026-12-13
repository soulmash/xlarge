use crate::error::{AppError, Result};

use super::xlsx::parse_xlsx;
use super::{MOST_BYTES, MOST_COLUMNS, MOST_ROWS};

// ─────────────────────────────── reading ─────────────────────────────────

/// A file as rows: its header, and each row with the number a spreadsheet
/// shows beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub headers: Vec<String>,
    pub rows: Vec<(i64, Vec<String>)>,
    pub encoding: &'static str,
    pub delimiter: u8,
}

/// The bytes as text, and which encoding they were in.
fn text_of(bytes: &[u8]) -> Result<(String, &'static str)> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((text.to_string(), "utf-8"));
    }
    // Windows-1254 leaves seven positions undefined. encoding_rs maps them to
    // C1 controls instead of failing, so they are refused here: a file with one
    // is not text, and a replacement character would hide the damage.
    if bytes
        .iter()
        .any(|byte| matches!(byte, 0x81 | 0x8D | 0x8E | 0x8F | 0x90 | 0x9D | 0x9E))
    {
        return Err(AppError::new("imports.not_text").on_field("file"));
    }
    let text = encoding_rs::WINDOWS_1254
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or_else(|| AppError::new("imports.not_text").on_field("file"))?;
    Ok((text.into_owned(), "windows-1254"))
}

/// Comma, semicolon or tab: whichever the header line has most of, outside
/// quotes.
fn delimiter_of(text: &str) -> u8 {
    let mut counts = [(b',', 0usize), (b';', 0), (b'\t', 0)];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            ',' if !quoted => counts[0].1 += 1,
            ';' if !quoted => counts[1].1 += 1,
            '\t' if !quoted => counts[2].1 += 1,
            _ => {}
        }
    }
    counts
        .iter()
        .max_by_key(|(_, n)| *n)
        .filter(|(_, n)| *n > 0)
        .map_or(b',', |(d, _)| *d)
}

/// Read a file the way a spreadsheet wrote it.
///
/// Each row is numbered as the spreadsheet numbers it: the header is row 1, a
/// blank line the reader skips still takes a row number, and a cell holding a
/// line break does not push the next row down.
pub fn parse(bytes: &[u8]) -> Result<Sheet> {
    parse_with(bytes, None)
}

/// The same, from one sheet of a workbook: the first when none is named.
pub fn parse_with(bytes: &[u8], sheet: Option<&str>) -> Result<Sheet> {
    if bytes.len() > MOST_BYTES {
        return Err(AppError::new("imports.too_large")
            .on_field("file")
            .with("most", MOST_BYTES));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return parse_xlsx(bytes, sheet);
    }
    parse_csv(bytes)
}

fn parse_csv(bytes: &[u8]) -> Result<Sheet> {
    let (text, encoding) = text_of(bytes)?;
    let delimiter = delimiter_of(&text);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut headers = None;
    let mut rows = vec![];
    // Where the last record's own text began, and how many line breaks its
    // cells held. A record is numbered from the one before it rather than
    // from the line the reader reports, because the reader reports the first
    // line it has not read yet: the blank lines in front of a record are
    // consumed while that record is read, so its reported line is the blank
    // one, not its own. Between the start of one record's text and the start
    // of the next lie the breaks inside its cells, its one terminator, and
    // then a line for every blank row.
    let mut row: i64 = 0;
    let mut before: Option<(usize, i64)> = None;
    for record in reader.records() {
        let record = record.map_err(|_| AppError::new("imports.not_csv").on_field("file"))?;
        if record.len() > MOST_COLUMNS {
            return Err(AppError::new("imports.too_many_columns")
                .on_field("file")
                .with("most", MOST_COLUMNS));
        }
        let at = past_terminators(&text, record.position().map_or(0, |p| p.byte() as usize));
        row = match before {
            None => 1 + lines_in(&text[..at]),
            Some((began, breaks)) => row + 1 + (lines_in(&text[began..at]) - breaks - 1).max(0),
        };
        before = Some((at, record.iter().map(lines_in).sum()));
        let cells: Vec<String> = record.iter().map(str::to_string).collect();
        if headers.is_none() {
            headers = Some(cells);
            continue;
        }
        // A row of empty cells is not a row, and keeps its number to itself.
        if cells.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        rows.push((row, cells));
        // Counted while reading, not after: a file of a million rows is
        // refused before a million rows are held in memory.
        if rows.len() > MOST_ROWS {
            return Err(AppError::new("imports.too_many_rows")
                .on_field("file")
                .with("most", MOST_ROWS));
        }
    }
    let headers = headers.ok_or_else(|| AppError::new("imports.empty").on_field("file"))?;
    Ok(Sheet {
        headers,
        rows,
        encoding,
        delimiter,
    })
}
/// The line breaks in a piece of text.
fn lines_in(text: &str) -> i64 {
    text.matches('\n').count() as i64
}

/// Past the line terminators standing at `at`: the ending of the row before,
/// and any blank row after it.
fn past_terminators(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    while matches!(bytes.get(at), Some(b'\r' | b'\n')) {
        at += 1;
    }
    at
}
