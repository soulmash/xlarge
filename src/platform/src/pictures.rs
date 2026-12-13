//! A picture's own record of where and how it was taken, removed before it is
//! kept (Yerly's P3 audit, 2026-10-08).
//!
//! A phone writes into every photo the place it was taken (EXIF GPS), the
//! camera, the moment, often its owner's name, and sometimes further pictures
//! after the first (depth and gain maps, each with an EXIF of its own). A
//! picture a stranger may download — a shop's photo on a public page — handed
//! all of it out. Only what a picture needs to be drawn is kept: its pixels,
//! its colour profile, and which way up it is, the one EXIF field a viewer
//! needs, since a phone records the turn instead of turning the pixels.
//!
//! Removed segment by segment, never decoded: a 48-megapixel photo decoded is
//! 190 MB, more than a server has to spare, and a JPEG encoded again is a worse
//! JPEG. JPEG, PNG and WebP are known by their first bytes, never by the type a
//! client claims. GIF has no such record and is kept as it is; anything else
//! is not a picture here. A picture whose structure cannot be followed is
//! refused rather than kept with whatever it holds.

use crate::error::{AppError, Result};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The bytes without what they say about where and how they were made, or
/// `None` when they are not a picture this knows, to be kept as they are.
pub fn without_metadata(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    let kept = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        jpeg(bytes)
    } else if bytes.starts_with(PNG) {
        png(bytes)
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        webp(bytes)
    } else {
        return Ok(None);
    };
    kept.map(Some)
        .ok_or_else(|| AppError::new("files.picture_unreadable"))
}

/// A JPEG's segments up to the end of its first picture. Kept: the tables,
/// the frame, the scans, JFIF, the colour profile and Adobe's colour
/// transform. Gone: EXIF (but its turn), XMP, IPTC, comments, every other
/// application segment, and whatever follows the first picture's end.
fn jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut at = 2;
    loop {
        // A marker: one 0xFF or more, then its code.
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        while *bytes.get(at)? == 0xFF {
            at += 1;
        }
        let code = bytes[at];
        at += 1;
        match code {
            0xD9 => {
                out.extend_from_slice(&[0xFF, 0xD9]);
                return Some(out);
            }
            0x01 | 0xD0..=0xD7 => {
                out.extend_from_slice(&[0xFF, code]);
                continue;
            }
            0x00 | 0xD8 => return None,
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        if length < 2 {
            return None;
        }
        let end = at.checked_add(length)?;
        let segment = bytes.get(at..end)?;
        let payload = &segment[2..];
        let keep = match code {
            0xE0 => payload.starts_with(b"JFIF\0"),
            0xE1 => {
                if let Some(tiff) = payload.strip_prefix(b"Exif\0\0")
                    && let Some(turn) = orientation(tiff)
                {
                    out.extend_from_slice(&only_the_turn(turn));
                }
                false
            }
            0xE2 => payload.starts_with(b"ICC_PROFILE\0"),
            0xEE => payload.starts_with(b"Adobe"),
            0xE3..=0xED | 0xEF | 0xFE => false,
            _ => true,
        };
        if keep {
            out.extend_from_slice(&[0xFF, code]);
            out.extend_from_slice(segment);
        }
        at = end;
        if code == 0xDA {
            // The scan's coded data runs to the next marker. In it, 0xFF is
            // followed by 0x00 (a 0xFF that is data) or a restart marker.
            let from = at;
            loop {
                let ff = at + bytes.get(at..)?.iter().position(|b| *b == 0xFF)?;
                let mut next = ff + 1;
                while *bytes.get(next)? == 0xFF {
                    next += 1;
                }
                if bytes[next] == 0x00 || (0xD0..=0xD7).contains(&bytes[next]) {
                    at = next + 1;
                    continue;
                }
                out.extend_from_slice(&bytes[from..ff]);
                at = ff;
                break;
            }
        }
    }
}

/// Which way up the picture is, from its EXIF: 2 to 8, or nothing when it is
/// the right way up already or cannot be read.
fn orientation(tiff: &[u8]) -> Option<u16> {
    let exif = exif::Reader::new().read_raw(tiff.to_vec()).ok()?;
    let turn = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
        .value
        .get_uint(0)?;
    u16::try_from(turn)
        .ok()
        .filter(|turn| (2..=8).contains(turn))
}

/// An EXIF segment that says one thing: which way up the picture is.
fn only_the_turn(turn: u16) -> [u8; 36] {
    let [high, low] = turn.to_be_bytes();
    [
        0xFF, 0xE1, 0x00, 0x22, // APP1, 34 bytes long
        b'E', b'x', b'i', b'f', 0x00, 0x00, // its name
        b'M', b'M', 0x00, 0x2A, 0x00, 0x00, 0x00, 0x08, // TIFF, big-endian, IFD0 at 8
        0x00, 0x01, // one entry
        0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, high, low, 0x00,
        0x00, // Orientation, SHORT
        0x00, 0x00, 0x00, 0x00, // no further IFD
    ]
}

/// A PNG's chunks up to its end, without EXIF, text and the time it was
/// last changed. A chunk's checksum covers only itself, so nothing is
/// computed again.
fn png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = PNG.to_vec();
    let mut at = PNG.len();
    loop {
        let length = u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
        let end = at
            .checked_add(12)?
            .checked_add(usize::try_from(length).ok()?)?;
        let chunk = bytes.get(at..end)?;
        let kind = &chunk[4..8];
        if !matches!(kind, b"eXIf" | b"tEXt" | b"zTXt" | b"iTXt" | b"tIME") {
            out.extend_from_slice(chunk);
        }
        at = end;
        if kind == b"IEND" {
            return Some(out);
        }
    }
}

/// A WebP's chunks without EXIF and XMP, the extended header's flags for them
/// cleared and the container's size said again.
fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    let declared = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
    let body = bytes.get(12..8usize.checked_add(usize::try_from(declared).ok()?)?)?;
    let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
    let mut at = 0;
    while at < body.len() {
        let size = usize::try_from(u32::from_le_bytes(
            body.get(at + 4..at + 8)?.try_into().ok()?,
        ))
        .ok()?;
        let end = at.checked_add(8)?.checked_add(size)?;
        let chunk = body.get(at..end)?;
        match &chunk[..4] {
            b"EXIF" | b"XMP " => {}
            fourcc => {
                let from = out.len();
                out.extend_from_slice(chunk);
                if fourcc == b"VP8X" {
                    // ICC, alpha, EXIF, XMP, animation: EXIF and XMP are no more.
                    *out.get_mut(from + 8)? &= !(0x08 | 0x04);
                }
                if size % 2 == 1 {
                    out.push(0);
                }
            }
        }
        at = end + size % 2;
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TIFF that says the picture is turned (6: a quarter turn), where it
    /// was taken, and who took it.
    fn tiff_turned_with_a_place() -> Vec<u8> {
        let mut t = b"MM\0\x2A\0\0\0\x08".to_vec();
        // IFD0 at 8: three entries.
        t.extend_from_slice(&[0x00, 0x03]);
        // Orientation = 6
        t.extend_from_slice(&[0x01, 0x12, 0x00, 0x03, 0, 0, 0, 1, 0x00, 0x06, 0, 0]);
        // Artist, ASCII, 16 bytes at 62
        t.extend_from_slice(&[0x01, 0x3B, 0x00, 0x02, 0, 0, 0, 16, 0, 0, 0, 62]);
        // GPS IFD at 78
        t.extend_from_slice(&[0x88, 0x25, 0x00, 0x04, 0, 0, 0, 1, 0, 0, 0, 78]);
        t.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(t.len(), 50);
        t.extend_from_slice(&[0; 12]);
        t.extend_from_slice(b"Ayse at home 41\0");
        // GPS IFD: one entry, GPSLatitudeRef = "N"
        t.extend_from_slice(&[0x00, 0x01]);
        t.extend_from_slice(&[0x00, 0x01, 0x00, 0x02, 0, 0, 0, 2, b'N', 0, 0, 0]);
        t.extend_from_slice(&[0, 0, 0, 0]);
        t
    }

    fn segment(code: u8, payload: &[u8]) -> Vec<u8> {
        let mut s = vec![0xFF, code];
        s.extend_from_slice(
            &u16::try_from(payload.len() + 2)
                .expect("short")
                .to_be_bytes(),
        );
        s.extend_from_slice(payload);
        s
    }

    /// A phone's photo, as far as its structure goes: JFIF, EXIF with a turn,
    /// a place and a name, XMP, a comment, a colour profile, a table, a frame,
    /// a scan whose data holds a stuffed 0xFF and a restart marker, its end,
    /// and a second picture after it with an EXIF of its own.
    fn a_phone_s_photo() -> Vec<u8> {
        let mut exif = b"Exif\0\0".to_vec();
        exif.extend_from_slice(&tiff_turned_with_a_place());
        let mut p = vec![0xFF, 0xD8];
        p.extend(segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"));
        p.extend(segment(0xE1, &exif));
        p.extend(segment(
            0xE1,
            b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta>Ayse at home</x:xmpmeta>",
        ));
        p.extend(segment(0xFE, b"taken at Ayse's"));
        p.extend(segment(0xE2, b"ICC_PROFILE\0\x01\x01colours"));
        p.extend(segment(0xE2, b"MPF\0second picture's offsets"));
        p.extend(segment(0xDB, &[0; 65]));
        p.extend(segment(0xC0, &[8, 0, 1, 0, 1, 1, 1, 0x11, 0]));
        p.extend(segment(0xDA, &[1, 1, 0, 0, 0x3F, 0]));
        p.extend_from_slice(&[0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56]);
        p.extend_from_slice(&[0xFF, 0xD9]);
        let mut second = vec![0xFF, 0xD8];
        second.extend(segment(0xE1, &exif));
        second.extend_from_slice(&[0xFF, 0xD9]);
        p.extend(second);
        p
    }

    fn holds(bytes: &[u8], what: &[u8]) -> bool {
        bytes.windows(what.len()).any(|w| w == what)
    }

    #[test]
    fn a_photo_keeps_its_pixels_and_its_turn_and_nothing_of_where_it_was_taken() {
        let photo = a_phone_s_photo();
        let kept = without_metadata(&photo)
            .expect("readable")
            .expect("a picture");
        for gone in [&b"Ayse"[..], b"xmpmeta", b"MPF\0", b"taken at"] {
            assert!(!holds(&kept, gone), "{}", String::from_utf8_lossy(gone));
        }
        // One EXIF, and it says only the turn.
        let tiff_at = kept
            .windows(6)
            .position(|w| w == b"Exif\0\0")
            .expect("the turn")
            + 6;
        let exif = exif::Reader::new()
            .read_raw(kept[tiff_at..tiff_at + 26].to_vec())
            .expect("an EXIF");
        assert_eq!(exif.fields().count(), 1);
        assert_eq!(orientation(&kept[tiff_at..tiff_at + 26]), Some(6));
        assert!(!holds(&kept[tiff_at + 26..], b"Exif\0\0"));
        // The colour profile, the tables, the frame and the scan, whole, and
        // the end of the first picture is the end.
        assert!(holds(&kept, b"ICC_PROFILE\0"));
        assert!(holds(
            &kept,
            &[0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56, 0xFF, 0xD9]
        ));
        assert!(kept.ends_with(&[0x56, 0xFF, 0xD9]));
        // Twice is once.
        assert_eq!(
            without_metadata(&kept).expect("readable"),
            Some(kept.clone())
        );
    }

    #[test]
    fn a_photo_the_right_way_up_keeps_no_exif_at_all() {
        let mut p = vec![0xFF, 0xD8];
        let mut exif = b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01".to_vec();
        exif.extend_from_slice(&[
            0x01, 0x12, 0x00, 0x03, 0, 0, 0, 1, 0x00, 0x01, 0, 0, 0, 0, 0, 0,
        ]);
        p.extend(segment(0xE1, &exif));
        p.extend(segment(0xDA, &[1, 1, 0, 0, 0x3F, 0]));
        p.extend_from_slice(&[0x01, 0xFF, 0xD9]);
        let kept = without_metadata(&p).expect("readable").expect("a picture");
        assert_eq!(
            kept,
            vec![
                0xFF, 0xD8, 0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 0x3F, 0, 0x01, 0xFF, 0xD9
            ]
        );
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut c = u32::try_from(data.len())
            .expect("short")
            .to_be_bytes()
            .to_vec();
        c.extend_from_slice(kind);
        c.extend_from_slice(data);
        c.extend_from_slice(&[0xAB, 0xCD, 0xEF, 0x01]);
        c
    }

    #[test]
    fn a_png_loses_its_text_its_exif_and_its_time() {
        let header = chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
        let profile = chunk(b"iCCP", b"colours\0\0x");
        let pixels = chunk(b"IDAT", &[0x78, 0x9C, 0x63, 0, 1]);
        let end = chunk(b"IEND", &[]);
        let mut png = PNG.to_vec();
        png.extend(&header);
        png.extend(chunk(b"tEXt", b"Location\0Ayse's street"));
        png.extend(chunk(b"eXIf", &tiff_turned_with_a_place()));
        png.extend(&profile);
        png.extend(chunk(b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0Ayse"));
        png.extend(chunk(b"tIME", &[7, 0xEA, 10, 8, 12, 0, 0]));
        png.extend(&pixels);
        png.extend(&end);
        png.extend_from_slice(b"Ayse after the end");
        let kept = without_metadata(&png)
            .expect("readable")
            .expect("a picture");
        let mut wanted = PNG.to_vec();
        for c in [&header, &profile, &pixels, &end] {
            wanted.extend(c);
        }
        assert_eq!(kept, wanted);
    }

    fn riff(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut c = kind.to_vec();
        c.extend_from_slice(&u32::try_from(data.len()).expect("short").to_le_bytes());
        c.extend_from_slice(data);
        if data.len() % 2 == 1 {
            c.push(0);
        }
        c
    }

    #[test]
    fn a_webp_loses_its_exif_and_xmp_and_says_so_in_its_header() {
        let header = riff(b"VP8X", &[0x2C, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let profile = riff(b"ICCP", b"colours");
        let pixels = riff(b"VP8L", &[0x2F, 0, 0, 0, 0]);
        let mut body = b"WEBP".to_vec();
        body.extend(&header);
        body.extend(&profile);
        body.extend(&pixels);
        body.extend(riff(b"EXIF", &tiff_turned_with_a_place()));
        body.extend(riff(b"XMP ", b"<x:xmpmeta>Ayse</x:xmpmeta>"));
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&u32::try_from(body.len()).expect("short").to_le_bytes());
        webp.extend(body);
        let kept = without_metadata(&webp)
            .expect("readable")
            .expect("a picture");
        assert!(!holds(&kept, b"Ayse") && !holds(&kept, b"EXIF") && !holds(&kept, b"XMP "));
        // ICC (0x20) stays; EXIF (0x08) and XMP (0x04) are gone.
        assert_eq!(kept[20], 0x20);
        let size = u32::from_le_bytes(kept[4..8].try_into().expect("four bytes"));
        assert_eq!(usize::try_from(size).expect("small"), kept.len() - 8);
        assert!(holds(&kept, &profile) && holds(&kept, &pixels));
    }

    #[test]
    fn what_is_not_a_picture_is_kept_and_a_broken_picture_is_refused() {
        assert_eq!(
            without_metadata(b"%PDF-1.7\n").expect("not a picture"),
            None
        );
        assert_eq!(
            without_metadata(b"GIF89a....").expect("kept as it is"),
            None
        );
        let photo = a_phone_s_photo();
        for cut in [3, 10, 40, photo.len() / 2] {
            let refused = without_metadata(&photo[..cut]).expect_err("cut short");
            assert_eq!(refused.code, "files.picture_unreadable");
        }
        let mut png = PNG.to_vec();
        png.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, b'I', b'H', b'D', b'R']);
        assert!(without_metadata(&png).is_err());
        let webp = b"RIFF\xFF\xFF\xFF\xFFWEBPVP8L".to_vec();
        assert!(without_metadata(&webp).is_err());
    }
}
