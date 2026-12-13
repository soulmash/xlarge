//! An incremental PAdES update of a PDF this product already wrote (spec 159).
//!
//! Typst writes the file. This appends a signature dictionary, a byte range
//! and a `/Contents` placeholder, then the revocation evidence in a DSS
//! dictionary (PAdES B-LT) and, when the file is tagged, a structure element
//! for the signature widget. It does not rewrite the original bytes and it
//! does not use a PDF library.

use sha2::{Digest, Sha256};

/// Hex digits reserved for the CMS (8 KiB of signature and timestamp).
const CONTENTS_HEX: usize = 16_384;

/// One dictionary entry, then the dictionary, in the order the file wrote them.
type Entry = (Vec<u8>, Vec<u8>);
type Dict = Vec<Entry>;

/// Revocation evidence embedded for long-term validation (PAdES B-LT).
///
/// OCSP when that source answered, otherwise the CRL. Empty means the file
/// carries no DSS dictionary.
#[derive(Debug, Clone, Default)]
pub struct ValidationData {
    /// The OCSP response, DER.
    pub ocsp: Option<Vec<u8>>,
    /// The CRL, DER.
    pub crl: Option<Vec<u8>>,
}

/// A PDF with a signature placeholder and the digest of its byte ranges.
pub struct Prepared {
    pdf: Vec<u8>,
    digest: [u8; 32],
    contents_at: usize,
}

impl Prepared {
    /// SHA-256 of the two byte ranges. The `/Contents` hex is outside them.
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }
}

/// Append a signature dictionary to `original` and hash the byte ranges.
///
/// `at` is the signing time, seconds since the Unix epoch, written as `/M`.
/// The original bytes stay a prefix of the result.
pub fn prepare(original: &[u8], at: i64) -> Result<Prepared, &'static str> {
    prepare_with(original, at, &ValidationData::default())
}

/// [`prepare`](prepare), also embedding `validation` and the widget's place
/// in a tagged structure tree.
pub(crate) fn prepare_with(
    original: &[u8],
    at: i64,
    validation: &ValidationData,
) -> Result<Prepared, &'static str> {
    let xref_at = last_startxref(original)?;
    let offsets = read_xref_table(original, xref_at)?;
    let trailer_at = trailer_keyword(original, xref_at)?;
    let trailer = read_trailer(original, trailer_at)?;
    let catalog = object_dict(original, &offsets, trailer.root)?;
    let path = page_path(original, &offsets, &catalog)?;
    let base = trailer.size;
    let mut next = base;
    let sig_id = next;
    next += 1;
    let field_id = next;
    next += 1;
    let node_ids: Vec<u32> = (0..path.len())
        .map(|_| {
            let id = next;
            next += 1;
            id
        })
        .collect();
    let page_id = *node_ids.last().ok_or("the pdf has no page")?;
    let old_page = *path.last().ok_or("the pdf has no page")?;
    let form_id = if entry(&catalog, b"StructTreeRoot")
        .and_then(parse_ref)
        .is_some()
    {
        let id = next;
        next += 1;
        Some(id)
    } else {
        None
    };
    let structure = match form_id {
        Some(form_id) => Some(structure_update(
            original, &offsets, &catalog, old_page, page_id, field_id, form_id,
        )?),
        None => None,
    };
    let ocsp_id = validation.ocsp.as_ref().map(|_| {
        let id = next;
        next += 1;
        id
    });
    let crl_id = validation.crl.as_ref().map(|_| {
        let id = next;
        next += 1;
        id
    });
    let dss_id = if ocsp_id.is_some() || crl_id.is_some() {
        let id = next;
        next += 1;
        Some(id)
    } else {
        None
    };
    let catalog_id = next;

    let mut pdf = original.to_vec();
    if !pdf.ends_with(b"\n") {
        pdf.push(b'\n');
    }
    let (sig_bytes, br_at_in_sig, contents_at_in_sig) = signature_object(sig_id, at);
    let sig_at = pdf.len();
    pdf.extend_from_slice(&sig_bytes);
    let contents_at = sig_at + contents_at_in_sig;
    let br_at = sig_at + br_at_in_sig;

    let mut field = vec![
        (b"Type".to_vec(), b"/Annot".to_vec()),
        (b"Subtype".to_vec(), b"/Widget".to_vec()),
        (b"FT".to_vec(), b"/Sig".to_vec()),
        (b"Rect".to_vec(), b"[0 0 0 0]".to_vec()),
        (b"V".to_vec(), format!("{sig_id} 0 R").into_bytes()),
        (b"T".to_vec(), b"(Qualified)".to_vec()),
        (b"F".to_vec(), b"132".to_vec()),
        (b"P".to_vec(), format!("{page_id} 0 R").into_bytes()),
    ];
    if let Some(update) = &structure {
        field.push((
            b"StructParent".to_vec(),
            format!("{}", update.struct_parent).into_bytes(),
        ));
    }
    let field_at = pdf.len();
    pdf.extend(write_object(field_id, &field));

    let mut node_at = Vec::new();
    for (index, old_id) in path.iter().copied().enumerate() {
        let mut dict = object_dict(original, &offsets, old_id)?;
        let is_page = index + 1 == path.len();
        if is_page {
            let annots = match take_entry(&mut dict, b"Annots") {
                Some(old) => insert_ref(&old, field_id).ok_or("the page annotations are broken")?,
                None => format!("[{field_id} 0 R]").into_bytes(),
            };
            set_entry(&mut dict, b"Annots", annots);
        } else {
            let child = path[index + 1];
            let kids = take_entry(&mut dict, b"Kids").ok_or("the page tree has no kids")?;
            let kids = replace_ref(&kids, child, node_ids[index + 1])
                .ok_or("the page tree does not name its page")?;
            set_entry(&mut dict, b"Kids", kids);
        }
        if index > 0 {
            set_entry(
                &mut dict,
                b"Parent",
                format!("{} 0 R", node_ids[index - 1]).into_bytes(),
            );
        }
        node_at.push(pdf.len());
        pdf.extend(write_object(node_ids[index], &dict));
    }

    let mut placed: Vec<(u32, usize)> = vec![(sig_id, sig_at), (field_id, field_at)];
    for (id, offset) in node_ids.iter().copied().zip(node_at) {
        placed.push((id, offset));
    }
    if let Some(update) = &structure {
        let at = pdf.len();
        pdf.extend(write_object(update.form_id, &update.form));
        placed.push((update.form_id, at));
        for (id, dict) in &update.rewritten {
            let at = pdf.len();
            pdf.extend(write_object(*id, dict));
            placed.push((*id, at));
        }
    }
    if let (Some(id), Some(bytes)) = (ocsp_id, validation.ocsp.as_deref()) {
        let at = pdf.len();
        pdf.extend(write_stream(id, "OCSP", bytes));
        placed.push((id, at));
    }
    if let (Some(id), Some(bytes)) = (crl_id, validation.crl.as_deref()) {
        let at = pdf.len();
        pdf.extend(write_stream(id, "CRL", bytes));
        placed.push((id, at));
    }
    if let Some(id) = dss_id {
        let at = pdf.len();
        pdf.extend(write_object(id, &dss_dict(ocsp_id, crl_id)));
        placed.push((id, at));
    }

    let mut catalog_dict = catalog;
    set_entry(
        &mut catalog_dict,
        b"Pages",
        format!("{} 0 R", node_ids[0]).into_bytes(),
    );
    catalog_dict.retain(|(name, _)| name != b"AcroForm");
    set_entry(
        &mut catalog_dict,
        b"AcroForm",
        format!("<< /Fields [{field_id} 0 R] /SigFlags 3 >>").into_bytes(),
    );
    if let Some(id) = dss_id {
        set_entry(&mut catalog_dict, b"DSS", format!("{id} 0 R").into_bytes());
    }
    let catalog_at = pdf.len();
    pdf.extend(write_object(catalog_id, &catalog_dict));
    placed.push((catalog_id, catalog_at));

    let xref_new = pdf.len();
    write_xref(&mut pdf, &placed);
    let new_size = catalog_id + 1;
    pdf.extend(
        format!("trailer\n<< /Size {new_size} /Prev {xref_at} /Root {catalog_id} 0 R").into_bytes(),
    );
    if let Some(info) = &trailer.info {
        pdf.extend(b" /Info ");
        pdf.extend_from_slice(info);
    }
    if let Some(file_id) = &trailer.file_id {
        pdf.extend(b" /ID ");
        pdf.extend_from_slice(file_id);
    }
    pdf.extend(format!(" >>\nstartxref\n{xref_new}\n%%EOF\n").into_bytes());

    let range1_len = contents_at;
    let range2_start = contents_at + CONTENTS_HEX;
    let range2_len = pdf.len() - range2_start;
    patch_four(&mut pdf, br_at, 0, range1_len, range2_start, range2_len);
    let digest = hash_ranges(&pdf, range1_len, range2_start, range2_len);
    Ok(Prepared {
        pdf,
        digest,
        contents_at,
    })
}

/// Write the CMS into the `/Contents` placeholder.
pub fn embed_signature(prepared: Prepared, signature: &[u8]) -> Result<Vec<u8>, &'static str> {
    let hex = hex::encode(signature);
    if hex.len() > CONTENTS_HEX {
        return Err("the signature does not fit");
    }
    let mut pdf = prepared.pdf;
    let at = prepared.contents_at;
    pdf[at..at + hex.len()].copy_from_slice(hex.as_bytes());
    Ok(pdf)
}

/// SHA-256 of the whole file, the digest the qualified row stores.
pub fn file_digest(pdf: &[u8]) -> [u8; 32] {
    Sha256::digest(pdf).into()
}

/// The hex digits of the signature `/Contents`, as byte offsets `[start, end)`.
pub fn contents_hex(pdf: &[u8]) -> Result<(usize, usize), &'static str> {
    let tag = b"/Contents <";
    let at = pdf
        .windows(tag.len())
        .rposition(|window| window == tag)
        .ok_or("the file has no signature contents")?;
    let start = at + tag.len();
    let end = pdf[start..]
        .iter()
        .position(|byte| *byte == b'>')
        .ok_or("the signature contents do not end")?
        + start;
    Ok((start, end))
}

/// Recompute the signature dictionary's byte-range digest.
pub fn byte_range_digest(pdf: &[u8]) -> Result<[u8; 32], &'static str> {
    let (range1_len, range2_start, range2_len) = read_byte_range(pdf)?;
    if range2_start < range1_len || range2_start + range2_len > pdf.len() {
        return Err("the byte range is outside the file");
    }
    Ok(hash_ranges(pdf, range1_len, range2_start, range2_len))
}

fn hash_ranges(pdf: &[u8], range1_len: usize, range2_start: usize, range2_len: usize) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(&pdf[..range1_len]);
    hasher.update(&pdf[range2_start..range2_start + range2_len]);
    hasher.finalize().into()
}

fn signature_object(id: u32, at: i64) -> (Vec<u8>, usize, usize) {
    let mut head = format!(
        "{id} 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /ETSI.CAdES.detached /ByteRange ["
    )
    .into_bytes();
    let br_at = head.len();
    head.extend(b"0000000000 0000000000 0000000000 0000000000");
    head.extend(b"] /Contents <");
    let contents_at = head.len();
    head.extend(std::iter::repeat_n(b'0', CONTENTS_HEX));
    let date = pdf_date(at);
    head.extend(format!("> /M ({date}) >>\nendobj\n").into_bytes());
    (head, br_at, contents_at)
}

fn pdf_date(at: i64) -> String {
    let days = at.div_euclid(86_400);
    let tod = at.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3600;
    let minute = (tod % 3600) / 60;
    let second = tod % 60;
    format!("D:{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}Z")
}

/// Howard Hinnant's civil_from_days. `days` is days since the Unix epoch.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year as i32, month as u32, day as u32)
}

fn write_object(id: u32, entries: &[Entry]) -> Vec<u8> {
    let mut out = format!("{id} 0 obj\n<<\n").into_bytes();
    for (name, value) in entries {
        out.extend(b"  /");
        out.extend_from_slice(name);
        out.push(b' ');
        out.extend_from_slice(value);
        out.push(b'\n');
    }
    out.extend(b">>\nendobj\n");
    out
}

fn write_entry(pdf: &mut Vec<u8>, offset: usize) {
    pdf.extend(format!("{offset:010} 00000 n\r\n").into_bytes());
}

fn write_xref(pdf: &mut Vec<u8>, placed: &[(u32, usize)]) {
    let mut entries = placed.to_vec();
    entries.sort_by_key(|(id, _)| *id);
    pdf.extend(b"xref\n");
    let mut index = 0;
    while index < entries.len() {
        let start = entries[index].0;
        let mut end = index;
        while end + 1 < entries.len() && entries[end + 1].0 == entries[end].0 + 1 {
            end += 1;
        }
        let count = end - index + 1;
        pdf.extend(format!("{start} {count}\n").into_bytes());
        for (_, offset) in &entries[index..=end] {
            write_entry(pdf, *offset);
        }
        index = end + 1;
    }
}

fn write_stream(id: u32, kind: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "{id} 0 obj\n<< /Type /{kind} /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    out.extend_from_slice(data);
    out.extend(b"\nendstream\nendobj\n");
    out
}

fn dss_dict(ocsp_id: Option<u32>, crl_id: Option<u32>) -> Dict {
    let mut entries = vec![(b"Type".to_vec(), b"/DSS".to_vec())];
    if let Some(id) = ocsp_id {
        entries.push((b"OCSPs".to_vec(), format!("[{id} 0 R]").into_bytes()));
    }
    if let Some(id) = crl_id {
        entries.push((b"CRLs".to_vec(), format!("[{id} 0 R]").into_bytes()));
    }
    entries
}

struct StructureUpdate {
    struct_parent: u32,
    form_id: u32,
    form: Dict,
    rewritten: Vec<(u32, Dict)>,
}

/// The widget joins the existing structure tree. Elements keep their object
/// numbers, so a parent's `/P` still names the element it did.
fn structure_update(
    pdf: &[u8],
    offsets: &[(u32, usize)],
    catalog: &[Entry],
    old_page: u32,
    new_page: u32,
    field_id: u32,
    form_id: u32,
) -> Result<StructureUpdate, &'static str> {
    let root_id = entry(catalog, b"StructTreeRoot")
        .and_then(parse_ref)
        .ok_or("the pdf has no structure tree")?;
    let mut root = object_dict(pdf, offsets, root_id)?;
    let struct_parent = entry(&root, b"ParentTreeNextKey")
        .and_then(parse_u32)
        .unwrap_or(0);
    let root_kids = entry(&root, b"K").ok_or("the structure tree has no children")?;
    let doc_id = first_ref(root_kids).ok_or("the structure tree has no document")?;
    let mut walk = Walk {
        pdf,
        offsets,
        old_page,
        new_page,
        form_id,
        seen: Vec::new(),
        rewritten: Vec::new(),
    };
    walk.rewrite(doc_id)?;
    let mut rewritten = walk.rewritten;
    note_struct_parent(&mut root, struct_parent, form_id)?;
    rewritten.push((root_id, root));
    let form = vec![
        (b"Type".to_vec(), b"/StructElem".to_vec()),
        (b"S".to_vec(), b"/Form".to_vec()),
        (b"P".to_vec(), format!("{doc_id} 0 R").into_bytes()),
        (
            b"K".to_vec(),
            format!("<< /Type /OBJR /Obj {field_id} 0 R /Pg {new_page} 0 R >>").into_bytes(),
        ),
    ];
    Ok(StructureUpdate {
        struct_parent,
        form_id,
        form,
        rewritten,
    })
}

struct Walk<'a> {
    pdf: &'a [u8],
    offsets: &'a [(u32, usize)],
    old_page: u32,
    new_page: u32,
    form_id: u32,
    seen: Vec<u32>,
    rewritten: Vec<(u32, Dict)>,
}

impl Walk<'_> {
    fn rewrite(&mut self, id: u32) -> Result<(), &'static str> {
        if self.seen.contains(&id) {
            return Ok(());
        }
        self.seen.push(id);
        if self.seen.len() > 64 {
            return Err("the structure tree is too deep");
        }
        let value = object_value(self.pdf, self.offsets, id)?;
        if !value.starts_with(b"<<") {
            for child in all_refs(&value) {
                self.rewrite(child)?;
            }
            return Ok(());
        }
        let mut dict = parse_dict(&value)?;
        let kind = entry(&dict, b"Type").unwrap_or(b"");
        if kind != b"/StructElem" && kind != b"/StructTreeRoot" {
            return Ok(());
        }
        repoint_page(&mut dict, self.old_page, self.new_page);
        let kids_raw = take_entry(&mut dict, b"K").unwrap_or_default();
        let children = all_refs(&kids_raw);
        // The walk starts at the document element, which is the first one seen.
        let kids = if self.seen.len() == 1 {
            append_kid(&kids_raw, self.form_id)
        } else {
            kids_raw
        };
        if !kids.is_empty() {
            set_entry(&mut dict, b"K", kids);
        }
        self.rewritten.push((id, dict));
        for child in children {
            self.rewrite(child)?;
        }
        Ok(())
    }
}

fn repoint_page(dict: &mut Dict, old: u32, new: u32) {
    for (_, value) in dict.iter_mut() {
        let mut current = value.clone();
        while let Some(updated) = replace_ref(&current, old, new) {
            current = updated;
        }
        *value = current;
    }
}

fn note_struct_parent(root: &mut Dict, key: u32, form_id: u32) -> Result<(), &'static str> {
    set_entry(
        root,
        b"ParentTreeNextKey",
        format!("{}", key + 1).into_bytes(),
    );
    match take_entry(root, b"ParentTree") {
        None => {
            set_entry(
                root,
                b"ParentTree",
                format!("<< /Nums [ {key} {form_id} 0 R ] >>").into_bytes(),
            );
            Ok(())
        }
        Some(value) if value.starts_with(b"<<") => {
            let mut tree = parse_dict(&value)?;
            let nums = take_entry(&mut tree, b"Nums").ok_or("the parent tree has no numbers")?;
            if !nums.starts_with(b"[") {
                return Err("the parent tree is not a list");
            }
            set_entry(&mut tree, b"Nums", append_nums(&nums, key, form_id)?);
            set_entry(root, b"ParentTree", write_inline_dict(&tree));
            Ok(())
        }
        Some(_) => Err("the parent tree is not a dictionary"),
    }
}

fn append_nums(nums: &[u8], key: u32, form_id: u32) -> Result<Vec<u8>, &'static str> {
    let end = nums
        .iter()
        .rposition(|byte| *byte == b']')
        .ok_or("the parent tree is broken")?;
    let mut out = nums[..end].to_vec();
    if out
        .last()
        .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'[')
    {
        out.push(b' ');
    }
    out.extend(format!("{key} {form_id} 0 R]").into_bytes());
    Ok(out)
}

fn append_kid(existing: &[u8], id: u32) -> Vec<u8> {
    if let Some(updated) = insert_ref(existing, id) {
        return updated;
    }
    if existing.is_empty() {
        return format!("[{id} 0 R]").into_bytes();
    }
    let mut out = b"[".to_vec();
    out.extend_from_slice(existing);
    out.extend(format!(" {id} 0 R]").into_bytes());
    out
}

fn all_refs(bytes: &[u8]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() && (index == 0 || !bytes[index - 1].is_ascii_digit()) {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            let Ok(number) = std::str::from_utf8(&bytes[start..index])
                .unwrap_or("")
                .parse::<u32>()
            else {
                continue;
            };
            let mut cursor = index;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if bytes.get(cursor) == Some(&b'0') {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if bytes.get(cursor) == Some(&b'R') {
                    out.push(number);
                    index = cursor + 1;
                }
            }
            continue;
        }
        index += 1;
    }
    out
}

fn write_inline_dict(entries: &[Entry]) -> Vec<u8> {
    let mut out = b"<<".to_vec();
    for (name, value) in entries {
        out.extend(b" /");
        out.extend_from_slice(name);
        out.push(b' ');
        out.extend_from_slice(value);
    }
    out.extend(b" >>");
    out
}

fn patch_four(pdf: &mut [u8], at: usize, a: usize, b: usize, c: usize, d: usize) {
    let text = format!("{a:010} {b:010} {c:010} {d:010}");
    pdf[at..at + text.len()].copy_from_slice(text.as_bytes());
}

struct Trailer {
    size: u32,
    root: u32,
    info: Option<Vec<u8>>,
    file_id: Option<Vec<u8>>,
}

fn last_startxref(pdf: &[u8]) -> Result<usize, &'static str> {
    let tag = b"startxref";
    let at = pdf
        .windows(tag.len())
        .rposition(|window| window == tag)
        .ok_or("the pdf has no cross-reference")?;
    let mut i = at + tag.len();
    skip_ws(pdf, &mut i);
    read_usize(pdf, &mut i).ok_or("the pdf has no cross-reference")
}

fn read_xref_table(pdf: &[u8], at: usize) -> Result<Vec<(u32, usize)>, &'static str> {
    let bytes = pdf.get(at..).ok_or("the cross-reference is not a table")?;
    if !bytes.starts_with(b"xref") {
        return Err("the cross-reference is not a table");
    }
    let mut i = at + 4;
    if pdf.get(i) == Some(&b'\r') {
        i += 1;
    }
    if pdf.get(i) == Some(&b'\n') {
        i += 1;
    }
    let mut offsets = Vec::new();
    loop {
        if pdf
            .get(i..)
            .is_some_and(|rest| rest.starts_with(b"trailer"))
        {
            break;
        }
        let start = read_u32(pdf, &mut i).ok_or("the cross-reference is short")?;
        skip_spaces(pdf, &mut i);
        let count = read_u32(pdf, &mut i).ok_or("the cross-reference is short")?;
        if pdf.get(i) == Some(&b'\r') {
            i += 1;
        }
        if pdf.get(i) == Some(&b'\n') {
            i += 1;
        }
        for n in 0..count {
            let entry = pdf.get(i..i + 20).ok_or("the cross-reference is short")?;
            i += 20;
            if entry[17] == b'n' {
                let offset = std::str::from_utf8(&entry[..10])
                    .ok()
                    .and_then(|text| text.parse().ok())
                    .ok_or("the cross-reference entry is not a number")?;
                offsets.push((start + n, offset));
            }
        }
    }
    Ok(offsets)
}

fn trailer_keyword(pdf: &[u8], xref_at: usize) -> Result<usize, &'static str> {
    let mut i = xref_at + 4;
    if pdf.get(i) == Some(&b'\r') {
        i += 1;
    }
    if pdf.get(i) == Some(&b'\n') {
        i += 1;
    }
    loop {
        if pdf
            .get(i..)
            .is_some_and(|rest| rest.starts_with(b"trailer"))
        {
            return Ok(i);
        }
        let _start = read_u32(pdf, &mut i).ok_or("the pdf has no trailer")?;
        skip_spaces(pdf, &mut i);
        let count = read_u32(pdf, &mut i).ok_or("the pdf has no trailer")?;
        if pdf.get(i) == Some(&b'\r') {
            i += 1;
        }
        if pdf.get(i) == Some(&b'\n') {
            i += 1;
        }
        i = i
            .checked_add(count as usize * 20)
            .ok_or("the pdf has no trailer")?;
    }
}

fn read_trailer(pdf: &[u8], at: usize) -> Result<Trailer, &'static str> {
    let mut i = at + b"trailer".len();
    skip_ws(pdf, &mut i);
    let start = i;
    parse_value(pdf, &mut i)?;
    let entries = parse_dict(&pdf[start..i])?;
    let size = entry(&entries, b"Size")
        .and_then(parse_u32)
        .ok_or("the pdf trailer has no size")?;
    let root = entry(&entries, b"Root")
        .and_then(parse_ref)
        .ok_or("the pdf has no catalog")?;
    Ok(Trailer {
        size,
        root,
        info: entry(&entries, b"Info").map(|raw| raw.to_vec()),
        file_id: entry(&entries, b"ID").map(|raw| raw.to_vec()),
    })
}

fn page_path(
    pdf: &[u8],
    offsets: &[(u32, usize)],
    catalog: &[Entry],
) -> Result<Vec<u32>, &'static str> {
    let mut id = entry(catalog, b"Pages")
        .and_then(parse_ref)
        .ok_or("the pdf has no page")?;
    let mut path = Vec::new();
    for _ in 0..16 {
        path.push(id);
        let dict = object_dict(pdf, offsets, id)?;
        let kind = entry(&dict, b"Type").ok_or("the page tree has no type")?;
        if kind == b"/Page" {
            return Ok(path);
        }
        if kind == b"/Pages" {
            let kids = entry(&dict, b"Kids").ok_or("the page tree has no kids")?;
            let kids = if kids.first() == Some(&b'[') {
                kids.to_vec()
            } else {
                let kid_id = parse_ref(kids).ok_or("the page tree has no kids")?;
                object_value(pdf, offsets, kid_id)?
            };
            id = first_ref(&kids).ok_or("the page tree is empty")?;
            continue;
        }
        return Err("the page tree is not a page");
    }
    Err("the page tree is too deep")
}

fn object_dict(pdf: &[u8], offsets: &[(u32, usize)], id: u32) -> Result<Dict, &'static str> {
    let value = object_value(pdf, offsets, id)?;
    parse_dict(&value)
}

fn object_value(pdf: &[u8], offsets: &[(u32, usize)], id: u32) -> Result<Vec<u8>, &'static str> {
    let offset = offsets
        .iter()
        .find(|(number, _)| *number == id)
        .map(|(_, offset)| *offset)
        .ok_or("the pdf is missing an object")?;
    let mut i = offset;
    skip_ws(pdf, &mut i);
    read_u32(pdf, &mut i).ok_or("the pdf object is broken")?;
    skip_ws(pdf, &mut i);
    read_u32(pdf, &mut i).ok_or("the pdf object is broken")?;
    skip_ws(pdf, &mut i);
    if pdf.get(i..).is_none_or(|rest| !rest.starts_with(b"obj")) {
        return Err("the pdf object is broken");
    }
    i += 3;
    skip_ws(pdf, &mut i);
    let start = i;
    parse_value(pdf, &mut i)?;
    Ok(pdf[start..i].to_vec())
}

fn entry<'a>(entries: &'a [Entry], name: &[u8]) -> Option<&'a [u8]> {
    entries
        .iter()
        .rev()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_slice())
}

fn take_entry(entries: &mut Dict, name: &[u8]) -> Option<Vec<u8>> {
    let index = entries.iter().rposition(|(key, _)| key == name)?;
    Some(entries.remove(index).1)
}

fn set_entry(entries: &mut Dict, name: &[u8], value: Vec<u8>) {
    if let Some(slot) = entries.iter_mut().rev().find(|(key, _)| key == name) {
        slot.1 = value;
    } else {
        entries.push((name.to_vec(), value));
    }
}

fn insert_ref(annots: &[u8], id: u32) -> Option<Vec<u8>> {
    let end = annots.iter().rposition(|byte| *byte == b']')?;
    let mut out = annots[..end].to_vec();
    out.extend(format!(" {id} 0 R").into_bytes());
    out.extend_from_slice(&annots[end..]);
    Some(out)
}

fn replace_ref(bytes: &[u8], old: u32, new: u32) -> Option<Vec<u8>> {
    let from = format!("{old} 0 R").into_bytes();
    let to = format!("{new} 0 R").into_bytes();
    let mut start = 0;
    while let Some(offset) = bytes[start..]
        .windows(from.len())
        .position(|window| window == from.as_slice())
    {
        let at = start + offset;
        let boundary = at == 0 || !bytes[at - 1].is_ascii_digit();
        if boundary {
            let mut out = bytes[..at].to_vec();
            out.extend_from_slice(&to);
            out.extend_from_slice(&bytes[at + from.len()..]);
            return Some(out);
        }
        start = at + 1;
    }
    None
}

fn first_ref(bytes: &[u8]) -> Option<u32> {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_digit()) {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let number = std::str::from_utf8(&bytes[start..i]).ok()?.parse().ok()?;
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes.get(j) == Some(&b'0') {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'R') {
                    return Some(number);
                }
            }
            continue;
        }
        i += 1;
    }
    None
}

fn parse_ref(raw: &[u8]) -> Option<u32> {
    let mut i = 0;
    skip_ws(raw, &mut i);
    let number = read_u32(raw, &mut i)?;
    skip_ws(raw, &mut i);
    let generation = read_u32(raw, &mut i)?;
    skip_ws(raw, &mut i);
    if generation == 0 && raw.get(i) == Some(&b'R') {
        Some(number)
    } else {
        None
    }
}

fn parse_u32(raw: &[u8]) -> Option<u32> {
    let mut i = 0;
    skip_ws(raw, &mut i);
    read_u32(raw, &mut i)
}

fn parse_dict(bytes: &[u8]) -> Result<Dict, &'static str> {
    let mut i = 0;
    skip_ws(bytes, &mut i);
    if bytes.get(i..).is_none_or(|rest| !rest.starts_with(b"<<")) {
        return Err("the pdf object is not a dictionary");
    }
    i += 2;
    let mut entries = Vec::new();
    loop {
        skip_ws(bytes, &mut i);
        if bytes.get(i..).is_some_and(|rest| rest.starts_with(b">>")) {
            return Ok(entries);
        }
        if bytes.get(i) != Some(&b'/') {
            return Err("the pdf dictionary is broken");
        }
        i += 1;
        let name_at = i;
        while i < bytes.len() && !is_delim(bytes[i]) {
            i += 1;
        }
        let name = bytes[name_at..i].to_vec();
        skip_ws(bytes, &mut i);
        let value_at = i;
        parse_value(bytes, &mut i)?;
        entries.push((name, bytes[value_at..i].to_vec()));
    }
}

fn parse_value(bytes: &[u8], i: &mut usize) -> Result<(), &'static str> {
    skip_ws(bytes, i);
    let byte = bytes.get(*i).copied().ok_or("the pdf object is broken")?;
    match byte {
        b'<' if bytes.get(*i + 1) == Some(&b'<') => {
            *i += 2;
            loop {
                skip_ws(bytes, i);
                if bytes.get(*i..).is_some_and(|rest| rest.starts_with(b">>")) {
                    *i += 2;
                    return Ok(());
                }
                if bytes.get(*i) != Some(&b'/') {
                    return Err("the pdf dictionary is broken");
                }
                *i += 1;
                while *i < bytes.len() && !is_delim(bytes[*i]) {
                    *i += 1;
                }
                skip_ws(bytes, i);
                parse_value(bytes, i)?;
            }
        }
        b'<' => {
            *i += 1;
            while *i < bytes.len() && bytes[*i] != b'>' {
                *i += 1;
            }
            if bytes.get(*i) != Some(&b'>') {
                return Err("the pdf string is broken");
            }
            *i += 1;
            Ok(())
        }
        b'[' => {
            *i += 1;
            loop {
                skip_ws(bytes, i);
                if bytes.get(*i) == Some(&b']') {
                    *i += 1;
                    return Ok(());
                }
                parse_value(bytes, i)?;
            }
        }
        b'(' => parse_literal(bytes, i),
        b'/' => {
            *i += 1;
            while *i < bytes.len() && !is_delim(bytes[*i]) {
                *i += 1;
            }
            Ok(())
        }
        b't' | b'f' | b'n' => {
            let word = if byte == b't' {
                b"true".as_slice()
            } else if byte == b'f' {
                b"false".as_slice()
            } else {
                b"null".as_slice()
            };
            if bytes.get(*i..).is_some_and(|rest| rest.starts_with(word)) {
                *i += word.len();
                Ok(())
            } else {
                Err("the pdf object is broken")
            }
        }
        b'+' | b'-' | b'0'..=b'9' | b'.' => {
            if byte == b'+' || byte == b'-' {
                *i += 1;
            }
            let mut saw_digit = false;
            while bytes.get(*i).is_some_and(|item| item.is_ascii_digit()) {
                saw_digit = true;
                *i += 1;
            }
            if bytes.get(*i) == Some(&b'.') {
                *i += 1;
                while bytes.get(*i).is_some_and(|item| item.is_ascii_digit()) {
                    saw_digit = true;
                    *i += 1;
                }
            }
            if !saw_digit {
                return Err("the pdf object is broken");
            }
            let after_number = *i;
            skip_ws(bytes, i);
            if read_u32(bytes, i).is_some() {
                skip_ws(bytes, i);
                if bytes.get(*i) == Some(&b'R')
                    && bytes.get(*i + 1).is_none_or(|next| is_delim(*next))
                {
                    *i += 1;
                    return Ok(());
                }
            }
            *i = after_number;
            Ok(())
        }
        _ => Err("the pdf object is broken"),
    }
}

fn parse_literal(bytes: &[u8], i: &mut usize) -> Result<(), &'static str> {
    *i += 1;
    let mut depth = 1;
    while *i < bytes.len() {
        match bytes[*i] {
            b'\\' => {
                *i += 1;
                if *i < bytes.len() {
                    *i += 1;
                }
            }
            b'(' => {
                depth += 1;
                *i += 1;
            }
            b')' => {
                depth -= 1;
                *i += 1;
                if depth == 0 {
                    return Ok(());
                }
            }
            _ => *i += 1,
        }
    }
    Err("the pdf string is broken")
}

fn read_byte_range(pdf: &[u8]) -> Result<(usize, usize, usize), &'static str> {
    let tag = b"/ByteRange [";
    let at = pdf
        .windows(tag.len())
        .rposition(|window| window == tag)
        .ok_or("the file has no byte range")?;
    let rest = pdf
        .get(at + tag.len()..at + tag.len() + 48)
        .ok_or("the byte range is short")?;
    let rest = std::str::from_utf8(rest).map_err(|_| "the byte range is not text")?;
    let mut nums = rest
        .split(|c: char| c == ']' || c.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
        .take(4);
    let _zero: usize = nums
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("the byte range is short")?;
    let range1_len = nums
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("the byte range is short")?;
    let range2_start = nums
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("the byte range is short")?;
    let range2_len = nums
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("the byte range is short")?;
    Ok((range1_len, range2_start, range2_len))
}

fn is_delim(byte: u8) -> bool {
    matches!(
        byte,
        b' ' | b'\t'
            | b'\n'
            | b'\r'
            | b'\x0c'
            | b'('
            | b')'
            | b'<'
            | b'>'
            | b'['
            | b']'
            | b'{'
            | b'}'
            | b'/'
            | b'%'
    )
}

fn skip_ws(bytes: &[u8], i: &mut usize) {
    while bytes
        .get(*i)
        .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'%')
    {
        if bytes[*i] == b'%' {
            while bytes
                .get(*i)
                .is_some_and(|byte| *byte != b'\n' && *byte != b'\r')
            {
                *i += 1;
            }
        } else {
            *i += 1;
        }
    }
}

fn skip_spaces(bytes: &[u8], i: &mut usize) {
    while bytes
        .get(*i)
        .is_some_and(|byte| *byte == b' ' || *byte == b'\t')
    {
        *i += 1;
    }
}

fn read_u32(bytes: &[u8], i: &mut usize) -> Option<u32> {
    let start = *i;
    while bytes.get(*i).is_some_and(|byte| byte.is_ascii_digit()) {
        *i += 1;
    }
    if *i == start {
        return None;
    }
    std::str::from_utf8(&bytes[start..*i]).ok()?.parse().ok()
}

fn read_usize(bytes: &[u8], i: &mut usize) -> Option<usize> {
    read_u32(bytes, i).map(|number| number as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_pdf() -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let bodies: [&[u8]; 3] = [
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
        ];
        let mut offsets = Vec::new();
        for (index, body) in bodies.iter().enumerate() {
            offsets.push(pdf.len());
            let number = index + 1;
            pdf.extend(format!("{number} 0 obj\n").into_bytes());
            pdf.extend_from_slice(body);
            pdf.extend(b"\nendobj\n");
        }
        let xref_at = pdf.len();
        pdf.extend(b"xref\n0 4\n");
        pdf.extend(b"0000000000 65535 f\r\n");
        for offset in offsets {
            pdf.extend(format!("{offset:010} 00000 n\r\n").into_bytes());
        }
        pdf.extend(
            format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF").into_bytes(),
        );
        pdf
    }

    #[test]
    fn an_incremental_update_keeps_the_original_and_skips_the_contents() {
        let original = tiny_pdf();
        let prepared = prepare(&original, 1_700_000_000).expect("prepared");
        assert!(prepared.pdf.starts_with(&original));
        assert_eq!(pdf_date(0), "D:19700101000000Z");
        assert_eq!(pdf_date(1_700_000_000), "D:20231114221320Z");
        let (start, end) = contents_hex(&prepared.pdf).expect("contents");
        let (range1, range2, range2_len) = read_byte_range(&prepared.pdf).expect("range");
        assert_eq!(range1, start);
        assert_eq!(range2, end);
        assert_eq!(range2 + range2_len, prepared.pdf.len());
        assert_eq!(
            byte_range_digest(&prepared.pdf).expect("digest"),
            prepared.digest()
        );
        let signed = embed_signature(prepared, b"sig-bytes").expect("fits");
        assert_eq!(
            byte_range_digest(&signed).expect("digest"),
            byte_range_digest(&{
                let mut same = signed.clone();
                let (hex_at, _) = contents_hex(&same).expect("contents");
                same[hex_at] ^= 1;
                same
            })
            .expect("digest")
        );
        assert!(
            signed
                .windows(b"/Type /Sig".len())
                .any(|window| window == b"/Type /Sig")
        );
        assert!(
            signed
                .windows(b"/ByteRange".len())
                .any(|window| window == b"/ByteRange")
        );
        assert!(
            !signed
                .windows(b"/StructParent".len())
                .any(|window| window == b"/StructParent"),
            "an untagged file does not grow a structure tree"
        );
    }
}
