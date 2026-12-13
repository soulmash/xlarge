use super::*;

fn cells(row: &[&str]) -> Vec<String> {
    row.iter().map(|c| c.to_string()).collect()
}

/// A ticked box is read from the words a spreadsheet uses for one, in
/// either language, and anything else is refused rather than guessed.
#[test]
fn a_ticked_box_is_read_from_yes_or_no() {
    let target = Target {
        action: "things.create".into(),
        title: "things.title.new".into(),
        columns: vec![Column {
            field: "checked".into(),
            label: "things.field.checked".into(),
            kind: "flag".into(),
            required: false,
            checks: vec![],
            options: vec![],
            names: vec![fold("checked")],
        }],
    };
    let mapping = BTreeMap::from([(0, "checked".to_string())]);
    // turkish-on-purpose: the Turkish words a laboratory's sheet holds.
    for (cell, answer) in [
        ("Yes", true),
        ("EVET", true),
        ("1", true),
        ("Hayır", false),
        ("no", false),
    ] {
        let input = row_input(&cells(&[cell]), &mapping, &target, b',').expect("read");
        assert_eq!(input["checked"], serde_json::Value::Bool(answer), "{cell}");
    }
    let err = row_input(&cells(&["maybe"]), &mapping, &target, b',').expect_err("a guess");
    assert_eq!(err.code, "imports.not_a_flag");
}

#[test]
fn a_file_is_read_the_way_a_spreadsheet_writes_it() {
    // A byte-order mark, semicolons, a quoted cell with a separator, a
    // line break and a doubled quote, CRLF, a blank line, a row of empty
    // cells, and a defused formula.
    let text = "\u{feff}name;note\r\n\"Acme; Ltd\";\"two\nlines \"\"quoted\"\"\"\r\n\r\n;\r\n'-Acme;'hello\r\nLast;x\r\n";
    let sheet = parse(text.as_bytes()).expect("reads");
    assert_eq!(sheet.delimiter, b';');
    assert_eq!(sheet.encoding, "utf-8");
    assert_eq!(sheet.headers, cells(&["name", "note"]));
    let numbers: Vec<i64> = sheet.rows.iter().map(|(n, _)| *n).collect();
    // Row 2 spans two lines and is still one row; row 3 is blank and row 4
    // empty cells, both skipped with their numbers kept.
    assert_eq!(numbers, vec![2, 5, 6], "{:?}", sheet.rows);
    assert_eq!(
        sheet.rows[0].1,
        cells(&["Acme; Ltd", "two\nlines \"quoted\""])
    );
    let marked = format!("{}{}", char::from(39), "\n=SUM(A1)");
    assert_eq!(undefused(&marked), "\n=SUM(A1)");
    assert_eq!(undefused("'-Acme"), "-Acme");
    assert_eq!(undefused("'hello"), "'hello");
    // A blank row in front of a row that holds something. The reader
    // reports the blank line as the next record's position, so the row
    // used to take the blank line's number and the number it should have
    // had was never given to anything: a person was sent to the line
    // above the one that was refused, in a file the product has already
    // removed.
    for (file, numbered) in [
        ("code,name\n\nA-1,One\nA-2,Two\n", vec![3, 4]),
        ("code,name\r\n\r\nA-1,One\r\nA-2,Two\r\n", vec![3, 4]),
        ("\n\ncode,name\nA-1,One\n", vec![4]),
        ("code,name\nA-1,One\n\n\n\nA-2,Two\n", vec![2, 6]),
    ] {
        let sheet = parse(file.as_bytes()).expect("reads");
        let numbers: Vec<i64> = sheet.rows.iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, numbered, "{file:?}");
    }
    // A file of more rows than may be loaded is refused while it is read,
    // not after every row of it is held.
    let many: String = std::iter::once("code,name\n".to_string())
        .chain((1..=MOST_ROWS + 1).map(|i| format!("A-{i},One\n")))
        .collect();
    let why = parse(many.as_bytes()).expect_err("too many rows");
    assert_eq!(why.code, "imports.too_many_rows");
    // Windows-1254, as Turkish Excel saves it.
    let turkish: &[u8] = b"ad,\xfeehir\n\xddstanbul \xd0\xfcven,\xc7ank\xfdr\xfd\n";
    let sheet = parse(turkish).expect("reads");
    assert_eq!(sheet.encoding, "windows-1254");
    // turkish-on-purpose: a Turkish spreadsheet's headers, cells and choices are what is being read.
    assert_eq!(sheet.headers, cells(&["ad", "şehir"]));
    assert_eq!(sheet.rows[0].1, cells(&["İstanbul Ğüven", "Çankırı"]));
    // A byte no code page defines is refused, not guessed.
    assert_eq!(
        parse(b"a\n\x81\n").expect_err("0x81").code,
        "imports.not_text"
    );
}

#[test]
fn a_day_and_a_decimal_are_read_the_way_a_turkish_spreadsheet_writes_them() {
    assert_eq!(day_of("15.01.2026").as_deref(), Some("2026-01-15"));
    assert_eq!(day_of("15/01/2026").as_deref(), Some("2026-01-15"));
    assert_eq!(day_of("2026-01-15").as_deref(), Some("2026-01-15"));
    assert_eq!(day_of("31.02.2026"), None);
    // A year written short is refused: `%Y` reads `26` as the year 26, and
    // a hire date two thousand years ago is worse than a refusal.
    assert_eq!(day_of("15.01.26"), None);
    assert_eq!(day_of("15/01/26"), None);
    let read = |cell: &str, delimiter: u8| number_of(cell, delimiter).ok();
    assert_eq!(read("0,05", b';').as_deref(), Some("0.05"));
    assert_eq!(read("1.234,5", b';').as_deref(), Some("1234.5"));
    assert_eq!(read("1.234.567", b';').as_deref(), Some("1234567"));
    // A point that groups nothing is the decimal mark of somebody who
    // writes them that way, and is read as one.
    assert_eq!(read("1234.5", b';').as_deref(), Some("1234.5"));
    assert_eq!(read("1234.5", b',').as_deref(), Some("1234.5"));
    // Both readings at once, a thousandfold apart: refused by its own code
    // rather than guessed either way.
    for cell in ["12.345", "1.500"] {
        let why = number_of(cell, b';').expect_err("two ways");
        assert_eq!(why.code, "imports.number_two_ways", "{cell}");
    }
    assert!(
        number_of("12,5", b',').is_err(),
        "in a comma file a comma is not a mark"
    );
    // Every kind of file asks the question, not only a semicolon one: ten
    // thousand read as ten is the same mistake from a tab or a comma file.
    for delimiter in *b",\t" {
        let why = number_of("10.000", delimiter).expect_err("two ways");
        assert_eq!(why.code, "imports.number_two_ways");
    }
    assert_eq!(read("6,5", b'\t').as_deref(), Some("6.5"));
    // A nought in front groups nothing: a decimal, whatever the file.
    for delimiter in *b",;\t" {
        assert_eq!(read("0.125", delimiter).as_deref(), Some("0.125"));
    }
}

fn partners() -> Target {
    let column = |field: &str, names: &[&str], required: bool| Column {
        field: field.into(),
        label: format!("partners.field.{field}"),
        kind: "text".into(),
        required,
        checks: vec![],
        options: vec![],
        names: names.iter().map(|n| fold(n)).collect(),
    };
    Target {
        action: "partners.create".into(),
        title: "partners.title.new".into(),
        columns: vec![
            column("name", &["name", "Name", "Unvan"], true),
            column(
                "taxNumber",
                // turkish-on-purpose: a Turkish spreadsheet's headers, cells and choices are what is being read.
                &["tax_number", "taxNumber", "Tax number", "Vergi numarası"],
                false,
            ),
            Column {
                kind: "choice".into(),
                options: vec![Choice {
                    value: "supplier".into(),
                    names: vec![fold("supplier"), fold("Tedarikçi")],
                }],
                ..column("kind", &["kind", "Tür"], false)
            },
        ],
    }
}

#[test]
fn a_column_is_known_by_its_field_or_its_label_in_any_language() {
    let target = partners();
    for header in [
        "tax_number",
        "taxNumber",
        "Tax number",
        // turkish-on-purpose: a Turkish spreadsheet's headers, cells and choices are what is being read.
        "VERGİ NUMARASI",
        "vergi numarası",
    ] {
        let (mapping, _) = resolve(&cells(&["Unvan", header]), &target, None, None).expect(header);
        assert_eq!(
            mapping.get(&1).map(String::as_str),
            Some("taxNumber"),
            "{header}"
        );
    }
    let (_, ignored) = resolve(&cells(&["name", "Notes"]), &target, None, None).expect("resolves");
    assert_eq!(ignored, cells(&["Notes"]));
    let row = row_input(
        &cells(&["Acme", "TEDARİKÇİ"]),
        &BTreeMap::from([(0, "name".into()), (1, "kind".into())]),
        &target,
        b',',
    )
    .expect("a choice by its label");
    assert_eq!(row["kind"], "supplier");
    assert_eq!(
        resolve(&cells(&["name", "Unvan"]), &target, None, None)
            .expect_err("twice")
            .code,
        "imports.column_twice"
    );
    assert_eq!(
        resolve(&cells(&["Tür"]), &target, None, None)
            .expect_err("no name")
            .code,
        "imports.missing_column"
    );
}

/// Two sheets as a spreadsheet writes them: shared strings, a number, a
/// day kept as a serial number under a date format, and a second sheet.
fn a_workbook() -> Vec<u8> {
    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
    let mut workbook = Workbook::new();
    let people = workbook.add_worksheet();
    people.set_name("People").expect("a sheet name");
    people.write_string(0, 0, "name").expect("a header");
    people.write_string(0, 1, "amount").expect("a header");
    people.write_string(0, 2, "day").expect("a header");
    people.write_string(1, 0, "Acme").expect("a cell");
    people.write_number(1, 1, 42).expect("a number");
    let date = Format::new().set_num_format("yyyy-mm-dd");
    people
        .write_datetime_with_format(
            1,
            2,
            ExcelDateTime::from_ymd(2026, 1, 15).expect("a day"),
            &date,
        )
        .expect("a day cell");
    let notes = workbook.add_worksheet();
    notes.set_name("Notes").expect("a sheet name");
    notes.write_string(0, 0, "note").expect("a header");
    notes.write_string(1, 0, "Second sheet").expect("a cell");
    workbook.save_to_buffer().expect("a workbook")
}

#[test]
fn a_workbook_is_read_from_its_first_sheet_or_a_named_one() {
    let bytes = a_workbook();
    let sheet = parse(&bytes).expect("the first sheet");
    assert_eq!(sheet.encoding, "xlsx");
    assert_eq!(sheet.delimiter, b',');
    assert_eq!(sheet.headers, cells(&["name", "amount", "day"]));
    assert_eq!(sheet.rows, vec![(2, cells(&["Acme", "42", "2026-01-15"]))]);
    // The day is a serial number under a date format, and is read as the
    // day it names.
    let serial = (chrono::NaiveDate::from_ymd_opt(2026, 1, 15).expect("a day")
        - chrono::NaiveDate::from_ymd_opt(1899, 12, 30).expect("the epoch"))
    .num_days()
    .to_string();
    assert_eq!(day_of_serial(&serial).as_deref(), Some("2026-01-15"));
    assert_eq!(day_of_serial("46037.5").as_deref(), Some("2026-01-15"));

    let named = parse_with(&bytes, Some("Notes")).expect("the named sheet");
    assert_eq!(named.headers, cells(&["note"]));
    assert_eq!(named.rows, vec![(2, cells(&["Second sheet"]))]);
    let missing = parse_with(&bytes, Some("Nowhere")).expect_err("no such sheet");
    assert_eq!(missing.code, "imports.no_such_sheet");
    // A file that says it is a workbook and is not one is refused.
    assert_eq!(
        parse(b"PK\x03\x04not a zip")
            .expect_err("not a workbook")
            .code,
        "imports.not_xlsx"
    );
}

/// An inline string is the other way a spreadsheet writes text, and is
/// read as the shared kind is.
#[test]
fn an_inline_string_and_a_serial_day_are_read() {
    let xml = "<worksheet><sheetData>\
            <row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Name</t></is></c></row>\
            <row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>Acme</t></is></c>\
                <c r=\"B2\" s=\"1\"><v>46037</v></c></row>\
            </sheetData></worksheet>";
    let styles = "<styleSheet><cellXfs count=\"2\">\
            <xf numFmtId=\"0\"/><xf numFmtId=\"14\"/></cellXfs></styleSheet>";
    let dates = date_styles_of(styles);
    assert_eq!(dates, vec![false, true]);
    let (headers, rows) = worksheet_rows(xml, &[], &dates).expect("the sheet");
    assert_eq!(headers, cells(&["Name"]));
    assert_eq!(rows, vec![(2, cells(&["Acme", "2026-01-15"]))]);
}

#[test]
fn a_workbook_over_the_limits_is_refused_before_it_is_read() {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    // An entry that unpacks past what one entry may be: a zip bomb is
    // refused by the size its own header states, before it is unpacked.
    let mut writer = ZipWriter::new(IoCursor::new(Vec::new()));
    writer
        .start_file(
            "xl/workbook.xml",
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .expect("an entry");
    writer
        .write_all(&vec![b'a'; crate::archive::MOST_ENTRY_BYTES as usize + 1])
        .expect("a large entry");
    let bytes = writer.finish().expect("a zip").into_inner();
    assert_eq!(
        parse(&bytes).expect_err("a zip bomb").code,
        "imports.zip_bomb"
    );

    // More rows than a form holds.
    let mut xml = String::from("<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row>");
    for row in 2..=MOST_ROWS + 2 {
        xml.push_str(&format!(
            "<row r=\"{row}\"><c r=\"A1\"><v>{row}</v></c></row>"
        ));
    }
    xml.push_str("</sheetData></worksheet>");
    assert_eq!(
        worksheet_rows(&xml, &[], &[])
            .expect_err("too many rows")
            .code,
        "imports.too_many_rows"
    );
}

/// A fixed seed, so a failure is the same bytes every time.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn bytes(rng: &mut Rng, len: usize) -> Vec<u8> {
    (0..len).map(|_| rng.next() as u8).collect()
}

/// Bytes a spreadsheet may hold: every one of these is a file this
/// reader refuses, and none of them may stop the process.
fn hostile(rng: &mut Rng, which: usize) -> Vec<u8> {
    const UNDEFINED: [u8; 7] = [0x81, 0x8D, 0x8E, 0x8F, 0x90, 0x9D, 0x9E];
    let mark = UNDEFINED[which % UNDEFINED.len()];
    match which % 8 {
        0 => Vec::new(),
        1 => {
            let len = 1 + rng.below(64);
            let mut out = bytes(rng, len);
            out[0] = mark;
            out
        }
        2 => {
            let base = b"name,amount\nAcme,1\n";
            let mut out = base[..rng.below(base.len())].to_vec();
            out.push(mark);
            out
        }
        3 => {
            let mut out = b"name,amount\nAcme,1\n".to_vec();
            let at = rng.below(out.len());
            out[at] ^= 1 << rng.below(8);
            out.push(mark);
            out
        }
        4 => {
            let digits = "9".repeat(1 + rng.below(4096));
            let mut out = format!("name,amount\nAcme,{digits}\n").into_bytes();
            out.push(mark);
            out
        }
        5 => {
            let mut out = vec![0xF0, 0x28, 0x8C, 0x28, mark];
            let len = rng.below(32);
            out.extend(bytes(rng, len));
            out
        }
        6 => {
            let mut out = vec![b'"'; 1 + rng.below(4096)];
            out.push(mark);
            out
        }
        _ => {
            let mut out = String::from("name\n");
            for row in 1..=MOST_ROWS + 1 {
                out.push_str(&format!("r{row}\n"));
            }
            out.into_bytes()
        }
    }
}

#[test]
fn hostile_bytes_are_refused_and_never_panic_the_reader() {
    let started = std::time::Instant::now();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for which in 0..2_000 {
        let input = hostile(&mut rng, which);
        let answer = parse(&input);
        assert!(answer.is_err(), "read {which}: {:?}", input);
    }
    // Catches a runaway reader; 2 s, then 10 s, failed on load alone.
    assert!(
        started.elapsed() < crate::db::TEST_BUDGET,
        "the hostile run took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_column_past_excel_s_last_is_refused() {
    // Excel's last column is XFD, the 16,384th. One past it is refused, and
    // so is an address whose letters run past what a column can name at all;
    // neither may ask the row for room it can never fill.
    for reference in ["XFE1", "AAAAAAAAAAAAAA1"] {
        let xml = format!(
            "<worksheet><sheetData><row r=\"1\">\
                 <c r=\"{reference}\"><v>1</v></c>\
             </row></sheetData></worksheet>"
        );
        let why = worksheet_rows(&xml, &[], &[]).expect_err("a column past the sheet");
        assert_eq!(why.code, "imports.too_many_columns", "{reference}");
    }
}

#[test]
fn an_addressed_cell_and_a_plain_one_are_held_to_the_same_last_column() {
    // A cell with no `r` takes the next column. That count must stop at XFD
    // as an address does, for a cell that holds a value and for one that
    // holds nothing.
    for empty in [false, true] {
        let cell = if empty { "<c/>" } else { "<c><v>1</v></c>" };
        let mut at_limit = String::from("<worksheet><sheetData><row r=\"1\"><c><v>1</v></c>");
        for _ in 1..MOST_COLUMNS {
            at_limit.push_str(cell);
        }
        at_limit.push_str("</row></sheetData></worksheet>");
        worksheet_rows(&at_limit, &[], &[]).expect("the last column");

        let past = at_limit.replace(
            "</row></sheetData></worksheet>",
            &format!("{cell}</row></sheetData></worksheet>"),
        );
        let why = worksheet_rows(&past, &[], &[]).expect_err("one past the last column");
        assert_eq!(why.code, "imports.too_many_columns", "empty: {empty}");
    }
}

#[test]
fn a_csv_past_excel_s_last_column_is_refused() {
    let line = vec!["x"; MOST_COLUMNS + 1].join(",");
    let why = parse(line.as_bytes()).expect_err("a row past the sheet");
    assert_eq!(why.code, "imports.too_many_columns");
}

#[test]
fn a_csv_file_over_the_size_limit_is_refused_before_it_is_read() {
    let bytes = vec![b'a'; MOST_BYTES + 1];
    let why = parse(&bytes).expect_err("a file past the limit");
    assert_eq!(why.code, "imports.too_large");
}
