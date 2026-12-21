//! One table, four ways out: a spreadsheet, a comma-separated file, a printed
//! page, and a roll of labels.
//!
//! The same rows a screen shows are the rows that leave the product. There is
//! no second query, no export-shaped copy of a list, and no module that writes
//! its own CSV: a module produces rows, the platform turns them into whatever
//! was asked for. The previous system had exports written four times, each with
//! its own idea of which columns mattered.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// A column, as a screen and a spreadsheet both understand it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// The field in each row.
    pub field: String,
    /// What to call it. A code, translated before it gets here: a file a person
    /// opens in Excel has to say "Unvan", not "partners.field.name".
    pub label: String,
    /// Numbers right, words left. The only formatting decision a table makes.
    #[serde(default)]
    pub numeric: bool,
}

impl Column {
    pub fn new(field: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            label: label.into(),
            numeric: false,
        }
    }

    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }
}

/// What is being exported: a title, some columns, and the rows themselves.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub title: String,
    pub columns: Vec<Column>,
    pub rows: Vec<serde_json::Value>,
    /// A line under the table: who asked for it, and when. Optional, because a
    /// spreadsheet somebody is about to sort does not want one.
    #[serde(default)]
    pub footer: Option<String>,
    /// How many rows this file holds when the list went on past what one file
    /// may carry. `None` means the file is the whole list.
    ///
    /// Every shape says so on its own face, because a file holding half a
    /// register and a file holding all of it look identical to whoever opens
    /// one, and the half is reconciled against as if it were the whole.
    #[serde(default)]
    pub cut_short: Option<usize>,
    /// The workspace's own logo, at the top of the printed page. Bytes rather
    /// than an id, because by the time a page is typeset the file store is no
    /// longer reachable — and a page that had to go and fetch something while
    /// it was being drawn is a page that can fail halfway.
    ///
    /// Never serialised: it is not part of what a table *is*, and a picture in
    /// the middle of a JSON body would be carried through every log and every
    /// error message that ever prints one.
    #[serde(skip)]
    pub logo: Option<Vec<u8>>,
    /// PDF files appended after the document, in order. Bytes, like the logo,
    /// so a page is drawn from what was already read and nothing is logged.
    #[serde(skip)]
    pub extra_pdfs: Vec<Vec<u8>>,
    /// What other modules put in the screen's slots, as the printed page says
    /// it: a line each, above the table (ADR 0025). An accreditation mark in
    /// phase 5 is one of these.
    #[serde(default)]
    pub marks: Vec<String>,
    /// What a document says about itself above its lines, a label and a value
    /// each: a quote's number, its customer, how long it stands. From the
    /// answer of the screen's own query (`printed.heading`), in the reader's
    /// words.
    #[serde(default)]
    pub heading: Vec<Line>,
    /// What it comes to, under its lines: the amount before tax, the tax by
    /// rate, the total (`printed.closing`).
    #[serde(default)]
    pub closing: Vec<Line>,
    /// What the page prints between its title and its footer, in the order a
    /// document's layout puts it (spec 038, `printed.blocks`). Empty is the
    /// page every document had before: the heading, the table, the closing.
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// A word across every page, for a page that is not the document itself:
    /// a layout drawn before it was saved (spec 038). Nothing on a real one.
    #[serde(default)]
    pub watermark: Option<String>,
    /// Which paper the printed page uses. A4 unless a till asks for its roll
    /// (spec 088). A spreadsheet and a comma-separated file ignore it.
    #[serde(default)]
    pub paper: Paper,
    /// A QR code drawn under the totals, from this text. Bytes are made when
    /// the page is typeset, so a spreadsheet never carries the picture.
    /// Never serialised: it is not part of what a table is.
    #[serde(skip)]
    pub qr: Option<String>,
    /// The words beside that code, already in the reader's language.
    #[serde(skip)]
    pub qr_label: Option<String>,
}

/// A line printed beside a document's table: a label and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub label: String,
    pub value: String,
}

/// One part of a printed page, in the order a layout puts the parts (spec
/// 038). Every document's page is built of these; a module that arranges its
/// own says which, and in what order, and the others get the platform's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    /// Labels and values on the left: what a document says about itself.
    Lines { lines: Vec<Line> },
    /// The rows, under the columns.
    Table,
    /// Labels and values on the right: what it comes to.
    Totals { lines: Vec<Line> },
    /// A paragraph, under its label when it has one.
    Text {
        #[serde(default)]
        label: Option<String>,
        text: String,
    },
    /// Who signs it: each label over a line to sign on and the name under
    /// it, side by side.
    Signatures { lines: Vec<Line> },
}

impl Table {
    pub fn new(
        title: impl Into<String>,
        columns: Vec<Column>,
        rows: Vec<serde_json::Value>,
    ) -> Self {
        Self {
            title: title.into(),
            columns,
            rows,
            footer: None,
            cut_short: None,
            logo: None,
            extra_pdfs: Vec::new(),
            marks: Vec::new(),
            heading: Vec::new(),
            closing: Vec::new(),
            blocks: Vec::new(),
            watermark: None,
            paper: Paper::A4,
            qr: None,
            qr_label: None,
        }
    }

    /// Draw this text as a QR code under the totals, with a label when one
    /// was given. An empty payload leaves the page as it was.
    pub fn with_qr(mut self, payload: impl Into<String>, label: Option<String>) -> Self {
        let payload = payload.into();
        if payload.is_empty() {
            self.qr = None;
            self.qr_label = None;
        } else {
            self.qr = Some(payload);
            self.qr_label = label.filter(|text| !text.is_empty());
        }
        self
    }

    /// The page's parts in a layout's order, in place of the heading, the
    /// table and the closing.
    pub fn with_blocks(mut self, blocks: Vec<Block>) -> Self {
        self.blocks = blocks;
        self
    }

    /// A word across every page: this is not the document itself.
    pub fn with_watermark(mut self, word: Option<String>) -> Self {
        self.watermark = word;
        self
    }

    /// Print on this paper. A4 is what every page used before a till's roll.
    pub fn with_paper(mut self, paper: Paper) -> Self {
        self.paper = paper;
        self
    }

    /// The page's parts, in order: the layout's, or the heading, the table
    /// and the closing.
    fn parts(&self) -> Vec<Block> {
        if !self.blocks.is_empty() {
            return self.blocks.clone();
        }
        vec![
            Block::Lines {
                lines: self.heading.clone(),
            },
            Block::Table,
            Block::Totals {
                lines: self.closing.clone(),
            },
        ]
    }

    /// What a document says about itself above its lines.
    pub fn with_heading(mut self, heading: Vec<Line>) -> Self {
        self.heading = heading;
        self
    }

    /// What it comes to, under its lines.
    pub fn with_closing(mut self, closing: Vec<Line>) -> Self {
        self.closing = closing;
        self
    }

    /// Print what the screen's slots say above the table.
    pub fn with_marks(mut self, marks: Vec<String>) -> Self {
        self.marks = marks;
        self
    }

    /// Print it on this workspace's own paper.
    pub fn with_logo(mut self, logo: Option<Vec<u8>>) -> Self {
        self.logo = logo;
        self
    }

    /// Append these PDFs, in order, after the document. An empty list leaves
    /// the page as it was.
    pub fn with_extra_pdfs(mut self, extra_pdfs: Vec<Vec<u8>>) -> Self {
        self.extra_pdfs = extra_pdfs;
        self
    }

    pub fn with_footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    /// Say that the list went on and this is where the file stopped.
    pub fn cut_short_at(mut self, rows: usize) -> Self {
        self.cut_short = Some(rows);
        self
    }

    /// What a file that is not the whole list says about itself: the count it
    /// holds, and a `+`.
    ///
    /// A number and a sign, because this line is read by whoever opens the file
    /// and the file does not know their language. It is deliberately the last
    /// thing in the table rather than only in the printed page's footer: two of
    /// the three shapes never had a footer at all, which is how a file that
    /// stopped at fifty thousand rows looked complete in a spreadsheet.
    fn ceiling_note(&self) -> Option<String> {
        self.cut_short.map(|rows| format!("… {rows}+"))
    }

    /// One cell, in a spreadsheet's own terms.
    ///
    /// A number is written as a number, so that a total at the bottom of
    /// somebody's spreadsheet adds up. Which values are numbers is the screen's
    /// declaration and not the JSON's: a decimal crosses the wire as a string
    /// (`docs/module-contract.md` rule 13), so deciding by the JSON type made
    /// every quantity and every amount a text cell — left aligned, flagged
    /// "number stored as text", and left out of `SUM`. The branch that wrote
    /// numbers was unreachable for exactly the columns it was written for.
    pub fn sheet_cell(&self, row: &serde_json::Value, column: &Column) -> Cell {
        match row.get(&column.field) {
            // A JSON fraction is a float already, so only a whole number can round.
            Some(serde_json::Value::Number(fraction)) if fraction.is_f64() => {
                Cell::Number(fraction.as_f64().unwrap_or_default())
            }
            Some(serde_json::Value::Number(number)) => {
                let text = number.to_string();
                as_a_sheet_number(&text).map_or(Cell::Text(text), Cell::Number)
            }
            Some(serde_json::Value::Bool(yes)) => Cell::Flag(*yes),
            _ => {
                let text = self.cell(row, column);
                match column.numeric.then(|| as_a_sheet_number(&text)).flatten() {
                    Some(number) => Cell::Number(number),
                    None => Cell::Text(text),
                }
            }
        }
    }

    /// One cell, as text. A missing field is empty rather than the word "null",
    /// which is what a person reading a spreadsheet expects.
    fn cell(&self, row: &serde_json::Value, column: &Column) -> String {
        match row.get(&column.field) {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(serde_json::Value::String(text)) => text.clone(),
            Some(serde_json::Value::Bool(yes)) => if *yes { "yes" } else { "no" }.to_string(),
            Some(other) => other.to_string(),
        }
    }
}

/// What one cell of a spreadsheet holds. Three kinds, because a spreadsheet has
/// three, and the choice between them is a decision a test can read rather than
/// a branch buried in the writing.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Number(f64),
    Flag(bool),
    Text(String),
}

/// A decimal as the number a spreadsheet can hold, or nothing.
///
/// A spreadsheet has no decimal: every number in one is a binary float, good
/// for about fifteen significant digits and no more. Quantities and amounts in
/// this product are decimals and cross the wire as text, so they are read back
/// here — and one that does not survive the crossing unchanged is left as text
/// rather than written as a number that is nearly right. A column that totals
/// to the wrong figure is worse than one that will not total at all.
fn as_a_sheet_number(text: &str) -> Option<f64> {
    use rust_decimal::prelude::{FromPrimitive, ToPrimitive};

    let exact: rust_decimal::Decimal = text.trim().parse().ok()?;
    let crossed = exact.to_f64()?;
    (rust_decimal::Decimal::from_f64(crossed)? == exact).then_some(crossed)
}

/// A comma-separated file, quoted the way every spreadsheet expects.
///
/// Written here rather than with a crate because the rule is four lines long
/// and a dependency for it would be four lines of somebody else's.
pub fn to_csv(table: &Table) -> String {
    let mut out = String::new();
    let labels: Vec<String> = table.columns.iter().map(|c| quote(&c.label)).collect();
    out.push_str(&labels.join(","));
    out.push_str("\r\n");
    for row in &table.rows {
        let cells: Vec<String> = table
            .columns
            .iter()
            .map(|column| quote(&table.cell(row, column)))
            .collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    if let Some(note) = table.ceiling_note() {
        out.push_str(&quote(&note));
        out.push_str("\r\n");
    }
    out
}

/// A field, quoted if it has to be. A quote inside becomes two quotes, which is
/// the one rule everybody who reads these files agrees on.
fn quote(value: &str) -> String {
    let value = defused(value);
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

/// A value a spreadsheet would run rather than show, made into text.
///
/// Excel, LibreOffice and Google Sheets all treat a cell that starts with `=`,
/// `+`, `-` or `@` as a formula when the file is opened, quoted or not. A
/// partner named `=HYPERLINK(...)` would become a link that sends the cell next
/// to it wherever the name says. An apostrophe in front is the mark every one
/// of them reads as "this is text". A number is left alone, because a balance
/// of -5 is a number and not an attack.
pub fn defused(value: &str) -> String {
    let like_a_formula = starts_a_formula(value);
    // `Decimal`, not `f64`: the product has one notion of what a number is, and
    // this is it. It is also the safer of the two here — anything it cannot read
    // as a number is quoted as text, which is the side to fail on.
    if like_a_formula && value.trim().parse::<rust_decimal::Decimal>().is_err() {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

/// Whether a spreadsheet would read the first character it sees as the start
/// of a formula. Spaces, tabs and line breaks are only what comes before it.
pub(crate) fn starts_a_formula(value: &str) -> bool {
    matches!(
        value
            .trim_start_matches([' ', '\t', '\r', '\n'])
            .chars()
            .next(),
        Some('=' | '+' | '-' | '@')
    )
}

/// A spreadsheet, as a real `.xlsx` file rather than a comma-separated one with
/// the wrong name. A person who double-clicks it gets columns, not a wizard.
pub fn to_xlsx(table: &Table) -> Result<Vec<u8>> {
    to_workbook(std::slice::from_ref(table))
}

/// Several tables as one spreadsheet, a sheet each, in their order (spec
/// 038): the laboratory's performance is four tables, and four files for one
/// period are four files somebody has to keep together. Two tables with one
/// name are told apart by a number, because a spreadsheet refuses two sheets
/// of one name.
pub fn to_workbook(tables: &[Table]) -> Result<Vec<u8>> {
    use rust_xlsxwriter::Workbook;

    let mut workbook = Workbook::new();
    let mut named: Vec<String> = Vec::new();
    for table in tables {
        let mut name = sheet_name(&table.title);
        let mut count = 1;
        while named.iter().any(|taken| taken.eq_ignore_ascii_case(&name)) {
            count += 1;
            let mark = format!(" ({count})");
            let room = 31usize.saturating_sub(mark.chars().count());
            name = format!(
                "{}{mark}",
                sheet_name(&table.title)
                    .chars()
                    .take(room)
                    .collect::<String>()
            );
        }
        named.push(name.clone());
        let sheet = workbook.add_worksheet();
        sheet
            .set_name(&name)
            .map_err(|err| spreadsheet_failed(err, "the sheet could not be named"))?;
        write_sheet(sheet, table)?;
    }
    workbook
        .save_to_buffer()
        .map_err(|err| spreadsheet_failed(err, "the spreadsheet could not be finished"))
}

/// One table on one sheet: its headings bold, a number written as one, the
/// line that says where a list stopped, columns as wide as what is in them.
fn write_sheet(sheet: &mut rust_xlsxwriter::Worksheet, table: &Table) -> Result<()> {
    use rust_xlsxwriter::Format;

    let heading = Format::new().set_bold();
    for (index, column) in table.columns.iter().enumerate() {
        sheet
            .write_string_with_format(0, index as u16, &column.label, &heading)
            .map_err(|err| spreadsheet_failed(err, "a heading could not be written"))?;
    }

    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, column) in table.columns.iter().enumerate() {
            let at = (row_index as u32 + 1, column_index as u16);
            match table.sheet_cell(row, column) {
                Cell::Number(number) => sheet.write_number(at.0, at.1, number),
                Cell::Flag(yes) => sheet.write_boolean(at.0, at.1, yes),
                Cell::Text(text) => sheet.write_string(at.0, at.1, &text),
            }
            .map_err(|err| spreadsheet_failed(err, "a cell could not be written"))?;
        }
    }

    if let Some(note) = table.ceiling_note() {
        sheet
            .write_string(table.rows.len() as u32 + 1, 0, &note)
            .map_err(|err| spreadsheet_failed(err, "the last line could not be written"))?;
    }

    // Columns as wide as what is in them, so nobody has to drag a divider
    // before they can read their own data.
    sheet.autofit();
    Ok(())
}

fn spreadsheet_failed(err: rust_xlsxwriter::XlsxError, what: &str) -> AppError {
    tracing::error!(error = %err, "{what}");
    AppError::internal("report.spreadsheet_failed")
}

/// A sheet name Excel will accept: at most thirty-one characters, and none of
/// the half-dozen it refuses.
fn sheet_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':'))
        .take(31)
        .collect();
    if cleaned.trim().is_empty() {
        "Sheet1".to_string()
    } else {
        cleaned
    }
}

/// The page, as Typst sees it.
///
/// The template is data handed to a typesetter, not a string of HTML pretending
/// to be a document. It is one file, it is here rather than in a module, and a
/// module that wants its own report ships its own template later without any of
/// this changing.
const TEMPLATE: &str = include_str!("../templates/table.typ");

/// A PDF, typeset by Typst.
///
/// Fonts come from Typst's own assets and are compiled into the binary, so a
/// server with no fonts installed still prints the same page as a laptop with
/// every font in the world.
pub fn to_pdf(table: &Table) -> Result<Vec<u8>> {
    written(&laid_out(table)?)
}

/// The printed page, laid out and not yet written: what a test reads the
/// words of.
fn laid_out(table: &Table) -> Result<typst_layout::PagedDocument> {
    // Typst takes its own values rather than JSON, so the table is handed over
    // in its terms: a dictionary of the title, the columns, the rows as text,
    // and the line at the bottom.
    let mut input = typst::foundations::Dict::new();
    input.insert("title".into(), text_value(&table.title));
    input.insert(
        "columns".into(),
        typst::foundations::Value::Array(
            table
                .columns
                .iter()
                .map(|column| {
                    let mut entry = typst::foundations::Dict::new();
                    entry.insert("label".into(), text_value(&column.label));
                    entry.insert(
                        "numeric".into(),
                        typst::foundations::Value::Bool(column.numeric),
                    );
                    typst::foundations::Value::Dict(entry)
                })
                .collect(),
        ),
    );
    input.insert(
        "rows".into(),
        typst::foundations::Value::Array(
            table
                .rows
                .iter()
                .map(|row| {
                    typst::foundations::Value::Array(
                        table
                            .columns
                            .iter()
                            .map(|column| text_value(&table.cell(row, column)))
                            .collect(),
                    )
                })
                .collect(),
        ),
    );
    // The line at the bottom, and what the file does not hold beside it.
    let footer = match (table.footer.as_deref(), table.ceiling_note()) {
        (Some(footer), Some(note)) => format!("{footer} · {note}"),
        (Some(footer), None) => footer.to_string(),
        (None, Some(note)) => note,
        (None, None) => String::new(),
    };
    input.insert("footer".into(), text_value(&footer));
    input.insert(
        "marks".into(),
        typst::foundations::Value::Array(table.marks.iter().map(|mark| text_value(mark)).collect()),
    );
    let lines = |lines: &[Line]| {
        typst::foundations::Value::Array(
            lines
                .iter()
                .map(|line| {
                    let mut entry = typst::foundations::Dict::new();
                    entry.insert("label".into(), text_value(&line.label));
                    entry.insert("value".into(), text_value(&line.value));
                    typst::foundations::Value::Dict(entry)
                })
                .collect(),
        )
    };
    // The page's parts in order, each a kind and what it holds; the template
    // decides how each kind looks, and this decides nothing but the order.
    input.insert(
        "parts".into(),
        typst::foundations::Value::Array(
            table
                .parts()
                .iter()
                .map(|part| {
                    let mut entry = typst::foundations::Dict::new();
                    let (kind, held) = match part {
                        Block::Lines { lines } => ("lines", Some(lines)),
                        Block::Table => ("table", None),
                        Block::Totals { lines } => ("totals", Some(lines)),
                        Block::Signatures { lines } => ("signatures", Some(lines)),
                        Block::Text { label, text } => {
                            entry.insert(
                                "label".into(),
                                label
                                    .as_deref()
                                    .map_or(typst::foundations::Value::None, text_value),
                            );
                            entry.insert("text".into(), text_value(text));
                            ("text", None)
                        }
                    };
                    entry.insert("kind".into(), text_value(kind));
                    entry.insert(
                        "lines".into(),
                        held.map_or_else(|| lines(&[]), |held| lines(held)),
                    );
                    typst::foundations::Value::Dict(entry)
                })
                .collect(),
        ),
    );
    input.insert(
        "watermark".into(),
        table
            .watermark
            .as_deref()
            .map_or(typst::foundations::Value::None, text_value),
    );
    // The workspace's own paper. Typst takes the picture as bytes, so the
    // template decides how big it is and where it sits, and this decides
    // nothing but whether there is one.
    input.insert(
        "logo".into(),
        match &table.logo {
            Some(bytes) => {
                typst::foundations::Value::Bytes(typst::foundations::Bytes::new(bytes.clone()))
            }
            None => typst::foundations::Value::None,
        },
    );
    // The payment code, drawn from its text. None, and the page has no QR.
    input.insert(
        "qr".into(),
        match &table.qr {
            Some(payload) => {
                typst::foundations::Value::Bytes(typst::foundations::Bytes::new(qr_svg(payload)?))
            }
            None => typst::foundations::Value::None,
        },
    );
    input.insert(
        "qr_label".into(),
        table
            .qr_label
            .as_deref()
            .map_or(typst::foundations::Value::None, text_value),
    );
    // Each extra file, and how many of its pages to append. Empty adds nothing.
    let mut extras = typst::foundations::Array::new();
    for bytes in &table.extra_pdfs {
        let pages = pdf_page_count(bytes)?;
        let mut entry = typst::foundations::Dict::new();
        entry.insert(
            "bytes".into(),
            typst::foundations::Value::Bytes(typst::foundations::Bytes::new(bytes.clone())),
        );
        entry.insert("pages".into(), typst::foundations::Value::Int(pages as i64));
        extras.push(typst::foundations::Value::Dict(entry));
    }
    input.insert("extras".into(), typst::foundations::Value::Array(extras));
    // A4 unless the caller asked for the till's roll (spec 088). The template
    // is the one place that turns the word into millimetres.
    input.insert("paper".into(), text_value(table.paper.as_str()));
    typeset(TEMPLATE, input)
}

/// Labels, one to a page, for a label printer.
const LABEL_TEMPLATE: &str = include_str!("../templates/label.typ");

/// Labels: one per row, each with a QR code of its first column.
///
/// The first column is what a scanner reads back — for a sample, its number,
/// which says nothing about the customer, rather than an id or an address that
/// would. The other columns are printed small under it, in the screen's order,
/// and an empty one is left out rather than printed as a blank line.
pub fn to_labels(table: &Table) -> Result<Vec<u8>> {
    written(&labels(table)?)
}

/// The labels, laid out and not yet written: what a test counts pages on.
pub fn labels(table: &Table) -> Result<typst_layout::PagedDocument> {
    let mut labels = Vec::new();
    for row in &table.rows {
        let mut cells = table.columns.iter().map(|column| table.cell(row, column));
        let code = cells.next().unwrap_or_default();
        let mut entry = typst::foundations::Dict::new();
        entry.insert("code".into(), text_value(&code));
        entry.insert(
            "qr".into(),
            if code.is_empty() {
                typst::foundations::Value::None
            } else {
                typst::foundations::Value::Bytes(typst::foundations::Bytes::new(qr_svg(&code)?))
            },
        );
        entry.insert(
            "lines".into(),
            typst::foundations::Value::Array(
                cells
                    .filter(|text| !text.is_empty())
                    .map(|text| text_value(&text))
                    .collect(),
            ),
        );
        labels.push(typst::foundations::Value::Dict(entry));
    }
    let mut input = typst::foundations::Dict::new();
    input.insert(
        "labels".into(),
        typst::foundations::Value::Array(labels.into_iter().collect()),
    );
    typeset(LABEL_TEMPLATE, input)
}

/// A QR code of this text, as SVG, which Typst draws as it is.
///
/// Error correction at M — the level most label printers' own software uses —
/// so a sticker scuffed in a fridge still scans.
pub fn qr_svg(payload: &str) -> Result<Vec<u8>> {
    let code = qrcode::QrCode::with_error_correction_level(payload.as_bytes(), qrcode::EcLevel::M)
        .map_err(|_| AppError::new("report.label_too_long").with("code", payload))?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .quiet_zone(true)
        .build()
        .into_bytes())
}

/// Lay a page out with Typst, from one of the platform's own templates.
fn typeset(
    template: &'static str,
    input: typst::foundations::Dict,
) -> Result<typst_layout::PagedDocument> {
    use typst_as_lib::TypstEngine;

    let engine = TypstEngine::builder()
        .main_file(template)
        // Our own set, never the machine's fonts: a page that looks different
        // on a laptop and on a server is a page nobody can check.
        .fonts(crate::fonts::typst())
        .build();
    engine.compile_with_input(input).output.map_err(|err| {
        tracing::error!(error = ?err, "the report could not be typeset");
        AppError::internal("report.pdf_failed")
    })
}

/// A laid-out document, as a PDF.
fn written(document: &typst_layout::PagedDocument) -> Result<Vec<u8>> {
    typst_pdf::pdf(document, &typst_pdf::PdfOptions::default()).map_err(|err| {
        tracing::error!(error = ?err, "the typeset report could not be written as a pdf");
        AppError::internal("report.pdf_failed")
    })
}

/// One string, as Typst holds strings.
fn text_value(text: &str) -> typst::foundations::Value {
    typst::foundations::Value::Str(text.into())
}

/// The paper a printed page is set on.
///
/// A4 is every document this product printed before a counter receipt asked
/// for a roll (spec 088). The roll is 80 mm wide and as long as the sale;
/// measured on typst 0.15.1, where a page height of `auto` grows to the
/// content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    #[default]
    A4,
    /// An 80 mm till roll.
    Roll,
}

impl Paper {
    pub fn as_str(self) -> &'static str {
        match self {
            Paper::A4 => "a4",
            Paper::Roll => "roll",
        }
    }
}

impl std::str::FromStr for Paper {
    type Err = AppError;

    fn from_str(raw: &str) -> Result<Self> {
        match raw {
            "a4" => Ok(Paper::A4),
            "roll" => Ok(Paper::Roll),
            other => Err(AppError::new("report.unknown_paper")
                .with("paper", other)
                .on_field("paper")),
        }
    }
}

/// What a caller asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Csv,
    Xlsx,
    Pdf,
    /// Labels for a label printer: one row to a sticker, a QR code of the
    /// first column on each. A PDF, like the printed page, sized for the roll.
    Label,
    /// A document the action wrote itself, such as an invoice's UBL-TR file
    /// (spec 020): its answer's `printed.xml`, handed over as it is.
    Xml,
    /// A file a person uploaded, such as a document's (spec 021): the
    /// attachment its answer's `printed.file` names, handed over as a download
    /// to whoever may read it.
    File,
}

impl Shape {
    pub fn as_str(self) -> &'static str {
        match self {
            Shape::Csv => "csv",
            Shape::Xlsx => "xlsx",
            Shape::Pdf => "pdf",
            Shape::Label => "label",
            Shape::Xml => "xml",
            Shape::File => "file",
        }
    }

    /// What the file is called at the end, which is what it is, not what it
    /// was asked for as: labels are a PDF.
    pub fn extension(self) -> &'static str {
        match self {
            Shape::Label => "pdf",
            other => other.as_str(),
        }
    }

    /// What a browser should be told this is.
    pub fn content_type(self) -> &'static str {
        match self {
            Shape::Csv => "text/csv; charset=utf-8",
            Shape::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Shape::Pdf | Shape::Label => "application/pdf",
            Shape::Xml => "application/xml; charset=utf-8",
            // The attachment's own, recorded when it was uploaded.
            Shape::File => "application/octet-stream",
        }
    }
}

impl std::str::FromStr for Shape {
    type Err = AppError;

    fn from_str(raw: &str) -> Result<Self> {
        match raw {
            "csv" => Ok(Shape::Csv),
            "xlsx" => Ok(Shape::Xlsx),
            "pdf" => Ok(Shape::Pdf),
            "label" => Ok(Shape::Label),
            "xml" => Ok(Shape::Xml),
            "file" => Ok(Shape::File),
            other => Err(AppError::new("report.unknown_shape").with("shape", other)),
        }
    }
}

/// How many pages a PDF holds.
///
/// Counted from the clear text: a `/Type /Page` leaf, or, when the leaves are
/// not in the clear, the largest `/Count` on a `/Type /Pages` node. An
/// encrypted file is refused, because a page cannot embed it. Measured against
/// the PDFs Typst 0.15.1 writes and against a clear-text page object.
pub fn pdf_page_count(bytes: &[u8]) -> Result<usize> {
    let head = &bytes[..bytes.len().min(2048)];
    if !head.windows(5).any(|window| window == b"%PDF-") {
        return Err(AppError::new("report.not_a_pdf"));
    }
    if bytes.windows(8).any(|window| window == b"/Encrypt") {
        return Err(AppError::new("report.pdf_unreadable"));
    }
    let leaves = page_leaves(bytes);
    if leaves > 0 {
        return Ok(leaves);
    }
    let counted = pages_count(bytes);
    if counted > 0 {
        return Ok(counted);
    }
    Err(AppError::new("report.pdf_unreadable"))
}

/// `/Type /Page` that is a leaf, not the `/Type /Pages` tree.
fn page_leaves(bytes: &[u8]) -> usize {
    let mut count = 0usize;
    let mut from = 0usize;
    while let Some(at) = find_at(bytes, b"/Type", from) {
        let mut cursor = at + 5;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes[cursor..].starts_with(b"/Page") {
            let after = cursor + 5;
            let next = bytes.get(after).copied();
            if next.is_none_or(|byte| !byte.is_ascii_alphanumeric()) {
                count += 1;
            }
        }
        from = at + 5;
    }
    count
}

/// The largest `/Count` written on a `/Type /Pages` node, which is the root
/// of a tree whose leaves are not in the clear.
fn pages_count(bytes: &[u8]) -> usize {
    let mut largest = 0usize;
    let mut from = 0usize;
    while let Some(at) = find_at(bytes, b"/Type", from) {
        let mut cursor = at + 5;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes[cursor..].starts_with(b"/Pages") {
            let window = &bytes[cursor..(cursor + 80).min(bytes.len())];
            if let Some(count) = count_after(window) {
                largest = largest.max(count);
            }
        }
        from = at + 5;
    }
    largest
}

fn count_after(window: &[u8]) -> Option<usize> {
    let at = find_at(window, b"/Count", 0)?;
    let mut cursor = at + 6;
    while cursor < window.len() && window[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    let rest = &window[cursor..];
    let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    std::str::from_utf8(&rest[..digits]).ok()?.parse().ok()
}

fn find_at(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| from + at)
}

/// One table, whichever shape was asked for.
pub fn render(table: &Table, shape: Shape) -> Result<Vec<u8>> {
    match shape {
        Shape::Csv => Ok(to_csv(table).into_bytes()),
        Shape::Xlsx => to_xlsx(table),
        Shape::Pdf => to_pdf(table),
        Shape::Label => to_labels(table),
        // Written by the action, not drawn from a table: the export route
        // hands it over before it would render anything.
        Shape::Xml | Shape::File => Err(AppError::new("report.written_by_the_action")),
    }
}

/// How long one file's drawing may take: the same deadline a read has, so a
/// list of fifty thousand rows cannot hold a request for ever.
pub const RENDER_DEADLINE: Duration = crate::db::READ_DEADLINE;

/// Draw a table off the threads that answer requests, within
/// [`RENDER_DEADLINE`].
///
/// Typesetting fifty thousand labels is seconds of arithmetic. On a Tokio
/// worker that is seconds in which nothing else in the process runs, so the
/// work goes to a blocking thread and the caller waits for it no longer than
/// a read waits. A blocking thread cannot be interrupted; a drawing cut off
/// here still finishes in the background, but its caller is free at once.
pub async fn render_off_worker(table: Table, shape: Shape) -> Result<Vec<u8>> {
    off_worker_within(RENDER_DEADLINE, move || render(&table, shape)).await
}

/// The same for a spreadsheet of several sheets (spec 038).
pub async fn workbook_off_worker(tables: Vec<Table>) -> Result<Vec<u8>> {
    off_worker_within(RENDER_DEADLINE, move || to_workbook(&tables)).await
}

/// Run one drawing off the async workers, with `deadline` as its limit.
async fn off_worker_within<T, F>(deadline: Duration, work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    let running = tokio::task::spawn_blocking(work);
    match tokio::time::timeout(deadline, running).await {
        Ok(joined) => joined.map_err(|err| {
            tracing::error!(error = %err, "the drawing of a report stopped");
            AppError::internal("report.render_failed")
        })?,
        Err(_) => {
            Err(AppError::took_too_long("report.render_too_long")
                .with("seconds", deadline.as_secs()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What an action in this product actually answers with: a balance is a
    /// decimal, and a decimal crosses the wire as a string because a float
    /// cannot hold one (`docs/module-contract.md` rule 13). The fixture used to
    /// carry `1250.5` as a JSON number — a shape nothing in the product emits,
    /// which is how a spreadsheet full of text cells passed its own test.
    fn partners() -> Table {
        Table::new(
            "Cariler",
            vec![
                Column::new("code", "Kod"),
                Column::new("name", "Unvan"),
                Column::new("balance", "Bakiye").numeric(),
            ],
            vec![
                serde_json::json!({ "code": "C-000001", "name": "Globex", "balance": "1250.5" }),
                serde_json::json!({ "code": "C-000002", "name": "Acme, Kimya", "balance": "0" }),
                serde_json::json!({ "code": "C-000003", "name": "Sirket \"A\"" }),
            ],
        )
    }

    #[test]
    fn a_comma_in_a_name_does_not_become_a_new_column() {
        let csv = to_csv(&partners());
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "Kod,Unvan,Bakiye");
        assert_eq!(lines[2], "C-000002,\"Acme, Kimya\",0");
        // A quote inside a field is doubled, which is the one rule every reader
        // of these files agrees on.
        assert_eq!(lines[3], "C-000003,\"Sirket \"\"A\"\"\",");
        // Ends with a carriage return and a newline, because that is what the
        // format says and what the older spreadsheets expect.
        assert!(csv.ends_with("\r\n"));
    }

    #[test]
    fn a_cell_a_spreadsheet_would_run_is_written_as_text() {
        assert_eq!(
            quote("=HYPERLINK(\"https://evil.example\")"),
            "\"'=HYPERLINK(\"\"https://evil.example\"\")\""
        );
        assert_eq!(quote("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(quote("+cmd"), "'+cmd");
        assert_eq!(quote("\t=1+1"), "'\t=1+1");
        // A number with a sign is still a number.
        assert_eq!(quote("-5"), "-5");
        assert_eq!(quote("+3.25"), "+3.25");
        // A line feed or a space before the marker does not hide it.
        assert_eq!(defused("\n=1+1"), format!("{}{}", char::from(39), "\n=1+1"));
        assert_eq!(
            defused("  @SUM(A1)"),
            format!("{}{}", char::from(39), "  @SUM(A1)")
        );
        assert_eq!(quote("Acme"), "Acme");
    }

    #[test]
    fn a_missing_value_is_empty_rather_than_the_word_null() {
        let csv = to_csv(&partners());
        assert!(!csv.contains("null"), "{csv}");
    }

    #[test]
    fn a_json_number_that_would_round_stays_text() {
        let table = partners();
        let cell = |value| {
            let row = serde_json::json!({ "balance": value });
            table.sheet_cell(&row, &table.columns[2])
        };
        for value in [
            serde_json::json!(9_007_199_254_740_993_i64),
            serde_json::json!(-9_007_199_254_740_993_i64),
            serde_json::json!(u64::MAX),
        ] {
            assert_eq!(cell(value.clone()), Cell::Text(value.to_string()));
        }
        assert_eq!(
            cell(serde_json::json!(9_007_199_254_740_992_i64)),
            Cell::Number(9_007_199_254_740_992.0)
        );
        // A JSON fraction is a float already, so writing it as one changes nothing.
        for value in [12.5, 0.1 + 0.2, 1e-7, 1e21, 1e300] {
            assert_eq!(cell(serde_json::json!(value)), Cell::Number(value));
        }
    }

    /// A quantity, an amount and a rate are decimals, and a decimal is a string
    /// on the wire. Deciding a cell's kind by the JSON type therefore made every
    /// one of them a text cell: left aligned, flagged "number stored as text",
    /// and adding up to nothing. What a column holds is the screen's
    /// declaration, and this is where that declaration is spent.
    #[test]
    fn a_decimal_reaches_a_spreadsheet_as_a_number() {
        let table = partners();
        let (code, balance) = (&table.columns[0], &table.columns[2]);

        assert_eq!(
            table.sheet_cell(&table.rows[0], balance),
            Cell::Number(1250.5)
        );
        assert_eq!(table.sheet_cell(&table.rows[1], balance), Cell::Number(0.0));
        // A row with no balance at all is an empty cell, not a nought.
        assert_eq!(
            table.sheet_cell(&table.rows[2], balance),
            Cell::Text(String::new())
        );
        // A column the screen does not call a number is text, however it reads.
        assert_eq!(
            table.sheet_cell(&table.rows[0], code),
            Cell::Text("C-000001".into())
        );

        // What a spreadsheet cannot hold stays text rather than being rounded
        // into a number that is nearly right: a float has fifteen significant
        // digits and a decimal in this product has twenty-eight.
        let deep = serde_json::json!({ "balance": "1.0000000000000000000000001" });
        assert_eq!(
            table.sheet_cell(&deep, balance),
            Cell::Text("1.0000000000000000000000001".into())
        );
        // And so does anything that is not a number.
        let words = serde_json::json!({ "balance": "not a number" });
        assert_eq!(
            table.sheet_cell(&words, balance),
            Cell::Text("not a number".into())
        );
    }

    /// A file that does not hold the whole list says so where the list ends, in
    /// every shape rather than only in the one that has a footer.
    #[test]
    fn a_file_that_stopped_short_says_so_on_its_last_line() {
        let whole = to_csv(&partners());
        assert!(!whole.contains('…'), "a whole list said otherwise: {whole}");

        let short = to_csv(&partners().cut_short_at(3));
        let lines: Vec<&str> = short.lines().collect();
        assert_eq!(lines.len(), 5, "header, three rows and the line: {short}");
        assert_eq!(lines[4], "… 3+");

        // The spreadsheet carries it too, which is where nobody could see it
        // before: only the printed page had a footer at all.
        let sheet = to_xlsx(&partners().cut_short_at(3)).expect("a spreadsheet");
        assert_eq!(&sheet[..2], b"PK");
    }

    #[test]
    fn a_spreadsheet_is_a_real_one() {
        let bytes = to_xlsx(&partners()).expect("a spreadsheet");
        // A zip file, which is what an xlsx is. A comma-separated file with the
        // wrong name would open as nonsense.
        assert_eq!(&bytes[..2], b"PK", "not a zip, so not a spreadsheet");
        assert!(bytes.len() > 1000, "suspiciously small: {}", bytes.len());
    }

    /// A spreadsheet that stops in the middle is refused by the zip reader
    /// rather than panicking out of it.
    #[test]
    fn a_truncated_spreadsheet_is_refused_rather_than_panicking() {
        let bytes = to_xlsx(&partners()).expect("a spreadsheet");
        let half = bytes[..bytes.len() / 2].to_vec();
        let opened = std::panic::catch_unwind(|| zip::ZipArchive::new(std::io::Cursor::new(half)));
        let refused = opened.expect("a truncated spreadsheet must not panic");
        assert!(
            refused.is_err(),
            "a spreadsheet that stops in the middle was read as a zip"
        );
    }

    /// Several tables are one spreadsheet, a sheet each, and two of one
    /// name are told apart (spec 038).
    #[test]
    fn several_tables_are_one_spreadsheet_a_sheet_each() {
        let bytes =
            to_workbook(&[partners(), partners(), samples_for_a_sheet()]).expect("a workbook");
        assert_eq!(&bytes[..2], b"PK");
        // The sheets' names are in the workbook's own list of them.
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
        let mut book = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/workbook.xml").expect("the workbook"),
            &mut book,
        )
        .expect("text");
        for name in [
            "name=\"Cariler\"",
            "name=\"Cariler (2)\"",
            "name=\"Labels\"",
        ] {
            assert!(book.contains(name), "{name}: {book}");
        }
    }

    fn samples_for_a_sheet() -> Table {
        let mut table = samples();
        table.title = "Labels".into();
        table
    }

    #[test]
    fn a_sheet_name_excel_would_refuse_is_made_acceptable() {
        assert_eq!(sheet_name("Cariler"), "Cariler");
        assert_eq!(sheet_name("2026/09 [taslak]"), "202609 taslak");
        assert_eq!(sheet_name(""), "Sheet1");
        assert_eq!(sheet_name(&"x".repeat(50)).chars().count(), 31);
    }

    #[test]
    fn a_shape_nobody_offers_is_refused() {
        assert_eq!("pdf".parse::<Shape>().expect("a shape"), Shape::Pdf);
        let err = "docx".parse::<Shape>().expect_err("not offered");
        assert_eq!(err.code, "report.unknown_shape");
    }

    #[test]
    fn a_pdf_is_a_pdf() {
        let bytes = to_pdf(&partners()).expect("a printed page");
        assert_eq!(&bytes[..5], b"%PDF-", "not a pdf at all");
        assert!(bytes.len() > 1000, "suspiciously small: {}", bytes.len());
        assert_fonts_are_ours(&bytes);
    }

    /// The page embeds fonts, and every one is in `crate::fonts`' set.
    fn assert_fonts_are_ours(pdf: &[u8]) {
        let embedded = crate::fonts::embedded_in(pdf).expect("lopdf opens the pdf");
        assert!(!embedded.is_empty(), "the page embeds no font at all");
        assert_eq!(
            crate::fonts::outside_the_set(pdf).expect("lopdf opens the pdf"),
            Vec::<String>::new(),
            "embedded: {embedded:?}"
        );
    }

    #[test]
    fn a_clear_pdf_s_pages_are_counted_and_an_encrypted_one_is_refused() {
        let one = b"%PDF-1.4\n1 0 obj << /Type /Page >> endobj\n%%EOF";
        assert_eq!(pdf_page_count(one).expect("one page"), 1);
        let tree = b"%PDF-1.4\n<< /Type /Pages /Count 2 >>\n";
        assert_eq!(pdf_page_count(tree).expect("a page tree"), 2);
        let pages = pdf_page_count(b"not a pdf").expect_err("not a pdf");
        assert_eq!(pages.code, "report.not_a_pdf");
        let locked = b"%PDF-1.4\n/Encrypt 5 0 R\n<< /Type /Page >>";
        let locked = pdf_page_count(locked).expect_err("encrypted");
        assert_eq!(locked.code, "report.pdf_unreadable");
        let printed = to_pdf(&partners()).expect("a printed page");
        assert_eq!(
            pdf_page_count(&printed).expect("the pages of a typeset pdf"),
            laid_out(&partners()).expect("laid out").pages().len()
        );
    }

    /// Extra PDFs are appended in the order they were given. Swapping them
    /// swaps the pages. None leaves the page as it was.
    #[test]
    fn extra_pdfs_are_appended_in_order() {
        let wide = to_pdf(&one_row("EXTRAALPHA", Paper::A4)).expect("an a4 page");
        let narrow = to_pdf(&one_row("EXTRABETA", Paper::Roll)).expect("a roll");
        let plain = laid_out(&partners()).expect("the page alone");
        let empty = laid_out(&partners().with_extra_pdfs(Vec::new())).expect("nothing appended");
        assert_eq!(empty.pages().len(), plain.pages().len());
        assert_eq!(words_on(&empty), words_on(&plain));

        let appended = laid_out(&partners().with_extra_pdfs(vec![wide.clone(), narrow.clone()]))
            .expect("both appended");
        let wide_pages = pdf_page_count(&wide).expect("a4 pages");
        let narrow_pages = pdf_page_count(&narrow).expect("roll pages");
        assert_eq!(
            appended.pages().len(),
            plain.pages().len() + wide_pages + narrow_pages
        );
        let widths = pdf_image_widths(&appended);
        assert_eq!(widths.len(), wide_pages + narrow_pages);
        assert!(
            widths[0] > widths[widths.len() - 1],
            "the wider page is not first: {widths:?}"
        );

        let swapped = laid_out(&partners().with_extra_pdfs(vec![narrow, wide])).expect("swapped");
        let swapped_widths = pdf_image_widths(&swapped);
        assert!(
            swapped_widths[0] < swapped_widths[swapped_widths.len() - 1],
            "swapping the files did not swap the pages: {swapped_widths:?}"
        );
    }

    fn one_row(title: &str, paper: Paper) -> Table {
        Table::new(
            title,
            vec![Column::new("name", "Name")],
            vec![serde_json::json!({ "name": title })],
        )
        .with_paper(paper)
    }

    /// The natural width of each appended PDF page, in the order printed.
    fn pdf_image_widths(document: &typst_layout::PagedDocument) -> Vec<f64> {
        fn walk(frame: &typst::layout::Frame, into: &mut Vec<f64>) {
            for (_, item) in frame.items() {
                match item {
                    typst::layout::FrameItem::Group(group) => walk(&group.frame, into),
                    typst::layout::FrameItem::Image(image, _, _)
                        if image.format()
                            == typst::visualize::ImageFormat::Vector(
                                typst::visualize::VectorFormat::Pdf,
                            ) =>
                    {
                        into.push(image.width());
                    }
                    _ => {}
                }
            }
        }
        let mut widths = Vec::new();
        for page in document.pages() {
            walk(&page.frame, &mut widths);
        }
        widths
    }

    /// How many pictures a laid-out page drew.
    fn images_on(document: &typst_layout::PagedDocument) -> usize {
        fn walk(frame: &typst::layout::Frame) -> usize {
            frame
                .items()
                .map(|(_, item)| match item {
                    typst::layout::FrameItem::Group(group) => walk(&group.frame),
                    typst::layout::FrameItem::Image(_, _, _) => 1,
                    _ => 0,
                })
                .sum()
        }
        document.pages().iter().map(|page| walk(&page.frame)).sum()
    }

    fn words_on(document: &typst_layout::PagedDocument) -> String {
        fn walk(frame: &typst::layout::Frame, into: &mut String) {
            for (_, item) in frame.items() {
                match item {
                    typst::layout::FrameItem::Group(group) => walk(&group.frame, into),
                    typst::layout::FrameItem::Text(text) => {
                        into.push_str(text.text.as_str());
                        into.push(' ');
                    }
                    _ => {}
                }
            }
        }
        let mut words = String::new();
        for page in document.pages() {
            walk(&page.frame, &mut words);
        }
        words
    }

    /// A document's heading and closing are printed with it: a quote's number
    /// and customer above its lines, what it comes to under them (spec 013).
    #[test]
    fn a_document_s_heading_and_closing_are_on_the_page() {
        let line = |label: &str, value: &str| Line {
            label: label.into(),
            value: value.into(),
        };
        let quote = partners()
            .with_heading(vec![
                line("Quote", "TKF-2026-0001"),
                line("Customer", "Deniz Su"),
            ])
            .with_closing(vec![
                line("Amount", "4803.34"),
                line("Total", "5730.67 TRY"),
            ]);
        let words = words_on(&laid_out(&quote).expect("a laid out page"));
        for said in ["TKF-2026-0001", "Deniz", "4803.34", "5730.67", "Total"] {
            assert!(words.contains(said), "{said} is not on the page: {words}");
        }
        let plain = words_on(&laid_out(&partners()).expect("a laid out page"));
        assert!(
            !plain.contains("TKF"),
            "a table with no heading printed one"
        );
        assert_eq!(&to_pdf(&quote).expect("a pdf")[..5], b"%PDF-");
    }

    /// A layout's parts are printed in its order (spec 038): a paragraph put
    /// above the table is above it, the signatures carry their names, a part
    /// left out is not there, and a draft says so on its face.
    #[test]
    fn a_layout_prints_its_parts_in_its_order() {
        let line = |label: &str, value: &str| Line {
            label: label.into(),
            value: value.into(),
        };
        let report = partners()
            .with_heading(vec![line("Quote", "TKF-2026-0001")])
            .with_blocks(vec![
                Block::Text {
                    label: Some("Note".into()),
                    text: "Results relate only to the items tested.\nSecond line.".into(),
                },
                Block::Table,
                Block::Lines {
                    lines: vec![line("Report no", "DR-S-000001")],
                },
                Block::Signatures {
                    lines: vec![line("Measured by", "Ann"), line("Approved by", "Ben")],
                },
            ]);
        let words = words_on(&laid_out(&report).expect("a laid out page"));
        let at = |said: &str| {
            words
                .find(said)
                .unwrap_or_else(|| panic!("{said} is not on the page: {words}"))
        };
        assert!(
            at("relate") < at("Globex"),
            "the paragraph is not above the table"
        );
        assert!(at("Second") > at("relate"));
        assert!(
            at("Globex") < at("DR-S-000001"),
            "the lines are not under the table"
        );
        assert!(at("DR-S-000001") < at("Ben"));
        assert!(
            !words.contains("TKF"),
            "a heading the layout left out was printed: {words}"
        );
        assert!(!words.contains("DRAFT"));

        let draft = report.with_watermark(Some("DRAFT".into()));
        let words = words_on(&laid_out(&draft).expect("a laid out page"));
        assert!(words.contains("DRAFT"), "{words}");
        assert_eq!(&to_pdf(&draft).expect("a pdf")[..5], b"%PDF-");
    }

    #[test]
    fn what_a_slot_says_is_printed_on_the_page() {
        let plain = to_pdf(&partners()).expect("a printed page");
        let marked = to_pdf(&partners().with_marks(vec![
            "Accredited by nobody yet: a test of the line where the mark goes.".into(),
        ]))
        .expect("a printed page with a mark");
        assert_eq!(&marked[..5], b"%PDF-");
        assert!(
            marked.len() > plain.len(),
            "the mark did not reach the page: {} bytes with, {} without",
            marked.len(),
            plain.len()
        );
    }

    fn samples() -> Table {
        Table::new(
            "Labels",
            vec![
                Column::new("code", "Number"),
                Column::new("description", "What it is"),
                Column::new("storedAt", "Kept"),
            ],
            vec![
                serde_json::json!({ "code": "S-000001", "description": "Well water", "storedAt": "Fridge 2" }),
                // turkish-on-purpose: a label prints what the laboratory typed.
                serde_json::json!({ "code": "S-000002", "description": "Kuyu suyu, İzmir" }),
                serde_json::json!({ "code": "", "description": "No number yet" }),
            ],
        )
    }

    /// Fifty thousand labels is the audit's size: the QR
    /// codes and the layout take seconds, and those seconds must not be spent
    /// on the one thread that answers the rest of the server.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn fifty_thousand_labels_are_drawn_off_the_async_worker() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

        let longest = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let pulsing = {
            let longest = longest.clone();
            let stop = stop.clone();
            tokio::spawn(async move {
                let mut last = std::time::Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    let gap = u64::try_from(last.elapsed().as_millis()).unwrap_or(u64::MAX);
                    longest.fetch_max(gap, Ordering::Relaxed);
                    last = std::time::Instant::now();
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
        };
        let rows: Vec<serde_json::Value> = (0..50_000)
            .map(|n| {
                serde_json::json!({
                    "code": format!("L-{n:06}"),
                    "description": format!("Label {n}"),
                })
            })
            .collect();
        let table = Table::new(
            "Labels",
            vec![
                Column::new("code", "Number"),
                Column::new("description", "What it is"),
            ],
            rows,
        );
        let drawing = tokio::spawn(async move {
            off_worker_within(crate::db::TEST_BUDGET, move || to_labels(&table)).await
        });
        let bytes = drawing
            .await
            .expect("the drawing task")
            .expect("fifty thousand labels");
        // One more tick after the drawing, so a blocking one is seen.
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let gap = longest.load(Ordering::Relaxed);
        stop.store(true, Ordering::Relaxed);
        pulsing.await.expect("the pulse");
        assert_eq!(&bytes[..5], b"%PDF-");
        assert!(
            gap < 5_000,
            "the drawing held the one async worker for {gap} ms without a tick"
        );
    }

    /// A drawing that runs past its deadline is answered, not waited for.
    #[tokio::test]
    async fn a_drawing_past_its_deadline_is_refused() {
        let refused = off_worker_within(std::time::Duration::from_secs(1), || {
            std::thread::sleep(std::time::Duration::from_millis(1_200));
            Ok(vec![b'x'])
        })
        .await
        .expect_err("a drawing past its deadline");
        assert_eq!(refused.code, "report.render_too_long");
        assert_eq!(refused.status, 503);
    }

    /// The export route's own door to a drawing is the one that leaves the
    /// async workers.
    #[tokio::test]
    async fn a_table_is_drawn_through_the_off_worker_door() {
        let bytes = render_off_worker(partners(), Shape::Pdf)
            .await
            .expect("a printed page");
        assert_eq!(&bytes[..5], b"%PDF-");
    }

    #[test]
    fn a_label_is_one_sticker_per_row() {
        let laid_out = labels(&samples()).expect("labels");
        assert_eq!(
            laid_out.pages().len(),
            3,
            "one label per row, no more and no fewer"
        );
        let bytes = to_labels(&samples()).expect("labels as a pdf");
        assert_eq!(&bytes[..5], b"%PDF-", "not a pdf at all");
        assert_fonts_are_ours(&bytes);
        assert_eq!("label".parse::<Shape>().expect("a shape"), Shape::Label);
        assert_eq!(Shape::Label.extension(), "pdf");
        assert_eq!(Shape::Label.content_type(), "application/pdf");
    }

    #[test]
    fn a_label_carries_its_first_column_as_a_qr_code() {
        let svg = String::from_utf8(qr_svg("S-000001").expect("a qr code")).expect("text");
        assert!(svg.contains("<svg"), "not an svg: {svg}");
        // A QR code of other text draws other squares.
        let other = String::from_utf8(qr_svg("S-000002").expect("a qr code")).expect("text");
        assert_ne!(svg, other);
        // And more than a QR code can hold is refused by name, not typeset
        // into something no scanner reads.
        let too_long = "x".repeat(5000);
        assert_eq!(
            qr_svg(&too_long).expect_err("too long").code,
            "report.label_too_long"
        );
    }

    /// A payment code is drawn on the page, and its label is printed. The
    /// payload itself stays in the picture: this checks the picture is there,
    /// and the invoice's own test reads the text back.
    #[test]
    fn a_payment_code_is_drawn_under_the_totals() {
        let payload = "BCD\n002\n1\nSCT\n\nAcme\nDE89370400440532013000\nEUR1.00\n\n\nN-1";
        let page = partners().with_qr(payload, Some("Pay by SEPA transfer".into()));
        let laid = laid_out(&page).expect("a page");
        assert_eq!(images_on(&laid), 1);
        assert!(words_on(&laid).contains("Pay by SEPA transfer"));
        let plain = laid_out(&partners()).expect("no code");
        assert_eq!(images_on(&plain), 0);
        let bytes = to_pdf(&page).expect("a pdf");
        assert_eq!(&bytes[..5], b"%PDF-");
    }

    /// A counter receipt is the same page at two widths (spec 088): A4, and an
    /// 80 mm roll. Both carry the sale's number and its totals.
    #[test]
    fn a_receipt_prints_at_eighty_millimetres_and_on_a4() {
        let line = |label: &str, value: &str| Line {
            label: label.into(),
            value: value.into(),
        };
        let receipt = Table::new(
            "Receipt",
            vec![
                Column::new("name", "Product"),
                Column::new("qty", "Quantity").numeric(),
                Column::new("gross", "Total").numeric(),
            ],
            vec![serde_json::json!({
                "name": "Filter paper",
                "qty": "3",
                "gross": "360.00",
            })],
        )
        .with_heading(vec![line("Number", "SAT-2026-0001")])
        .with_closing(vec![
            line("Before VAT", "300.00"),
            line("VAT", "20% 60.00"),
            line("Total", "360.00 TRY"),
        ]);
        let roll_table = receipt.clone().with_paper(Paper::Roll);
        let a4 = laid_out(&receipt).expect("an A4 page");
        let roll = laid_out(&roll_table).expect("a roll");
        let size = |document: &typst_layout::PagedDocument| {
            let page = &document.pages()[0];
            let frame = page.frame.size();
            (frame.x.to_mm(), frame.y.to_mm())
        };
        let (a4_w, a4_h) = size(&a4);
        let (roll_w, roll_h) = size(&roll);
        assert!(
            (a4_w - 210.0).abs() < 0.5 && (a4_h - 297.0).abs() < 0.5,
            "A4 is 210 × 297 mm, got {a4_w:.1} × {a4_h:.1}"
        );
        assert!(
            (roll_w - 80.0).abs() < 0.5,
            "the roll is 80 mm wide, got {roll_w:.1}"
        );
        assert!(
            roll_h < a4_h,
            "a short sale does not fill an A4 page: roll {roll_h:.1} mm, A4 {a4_h:.1} mm"
        );
        for (name, document) in [("A4", &a4), ("roll", &roll)] {
            let words = words_on(document);
            assert!(
                words.contains("SAT-2026-0001"),
                "{name} left the number off: {words}"
            );
            assert!(
                words.contains("360.00"),
                "{name} left the total off: {words}"
            );
        }
        assert_eq!(&to_pdf(&receipt).expect("an A4 pdf")[..5], b"%PDF-");
        assert_eq!(&to_pdf(&roll_table).expect("a roll pdf")[..5], b"%PDF-");
        assert_eq!("roll".parse::<Paper>().expect("a paper"), Paper::Roll);
        assert_eq!(
            "poster".parse::<Paper>().expect_err("not a paper").code,
            "report.unknown_paper"
        );
    }
}

/// Every CSV writer in the workspace defuses a cell a spreadsheet would run.
/// A new writer that forgets is found here, rather than in the mail of whoever
/// opened the file.
#[test]
fn every_csv_writer_defuses_a_formula() {
    use std::path::{Path, PathBuf};

    fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("the source tree") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("src"), &mut files);
    let mut writers = 0;
    for path in files {
        let text = std::fs::read_to_string(&path).expect("a source file");
        let mut from = 0;
        while let Some(at) = text[from..].find("csv::Writer") {
            let at = from + at;
            // One writer belongs to one function. Take the whole of it: from
            // its own `fn` to the `}` that closes it at the start of a line.
            let begin = [
                "\nfn ",
                "\npub fn ",
                "\nasync fn ",
                "\npub async fn ",
                "\npub(crate) fn ",
                "\npub(super) fn ",
            ]
            .iter()
            .filter_map(|marker| text[..at].rfind(marker).map(|found| found + 1))
            .max()
            .unwrap_or(0);
            let end = text[at..]
                .find("\n}")
                .map_or(text.len(), |found| at + found + 2);
            let function = &text[begin..end];
            let name = function.lines().next().unwrap_or("a writer");
            assert!(
                function.contains("defused"),
                "{}: {name} writes a CSV without defusing a formula",
                path.display()
            );
            writers += 1;
            from = at + "csv::Writer".len();
        }
    }
    assert!(
        writers > 0,
        "no CSV writer found; the scan looked in the wrong place"
    );
}
