//! The fonts every PDF this product writes is set in.
//!
//! No template names a font, so Typst uses its defaults: Libertinus Serif for
//! text, DejaVu Sans Mono for raw text and New Computer Modern Math for
//! equations (measured on typst 0.15.1). These are those files, copied from
//! typst-assets 0.15.1 into `src/platform/fonts/` beside their licences and
//! compiled in, so a server with no fonts installed still prints, and a page
//! looks the same on a laptop and on a server.
//!
//! The set is ours rather than typst-assets' embedded one because that one also
//! carries NewCM10-Regular, the one GPL-3.0 file in it (with the Font and
//! Distribution Exceptions), which no page here needs. The
//! `typst-kit-embed-fonts` feature that brought it into the binary is off;
//! `fonts::tests` and the PDF tests hold that every font a page embeds is one
//! of these.

use std::sync::OnceLock;

use typst::foundations::Bytes;
use typst::text::Font;

/// One file of the set: its name under `src/platform/fonts/` and its bytes.
pub struct FontFile {
    pub file: &'static str,
    pub bytes: &'static [u8],
}

macro_rules! font {
    ($file:literal) => {
        FontFile {
            file: $file,
            bytes: include_bytes!(concat!("../fonts/", $file)),
        }
    };
}

/// Every font a page can be set in. Libertinus Serif (OFL-1.1), DejaVu Sans
/// Mono (Bitstream Vera terms) and New Computer Modern Math (GUST Font
/// License); their licences are in `src/platform/fonts/`.
pub const FILES: [FontFile; 12] = [
    font!("LibertinusSerif-Regular.otf"),
    font!("LibertinusSerif-Bold.otf"),
    font!("LibertinusSerif-Italic.otf"),
    font!("LibertinusSerif-BoldItalic.otf"),
    font!("LibertinusSerif-Semibold.otf"),
    font!("LibertinusSerif-SemiboldItalic.otf"),
    font!("DejaVuSansMono.ttf"),
    font!("DejaVuSansMono-Bold.ttf"),
    font!("DejaVuSansMono-Oblique.ttf"),
    font!("DejaVuSansMono-BoldOblique.ttf"),
    font!("NewCMMath-Regular.otf"),
    font!("NewCMMath-Book.otf"),
];

/// The set, parsed once, for `TypstEngine::builder().fonts(..)`. A `Font` is
/// a shared handle, so the copy each engine gets is cheap.
pub fn typst() -> Vec<Font> {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            FILES
                .iter()
                .flat_map(|file| Font::iter(Bytes::new(file.bytes)))
                .collect()
        })
        .clone()
}

/// The PostScript name of every font in the set: what a PDF records as the
/// font's `/BaseFont`, after the subset tag.
pub fn postscript_names() -> Vec<String> {
    typst().iter().filter_map(Font::post_script_name).collect()
}

/// The name of every font a PDF embeds, without its subset tag
/// (`ABCDEF+LibertinusSerif-Regular` reads `LibertinusSerif-Regular`),
/// sorted and once each. None when the bytes are not a PDF lopdf can open.
pub fn embedded_in(pdf: &[u8]) -> Option<Vec<String>> {
    let document = lopdf::Document::load_mem(pdf).ok()?;
    let mut names = std::collections::BTreeSet::new();
    for object in document.objects.values() {
        let Ok(dict) = object.as_dict() else { continue };
        let is_font = dict
            .get(b"Type")
            .and_then(lopdf::Object::as_name)
            .is_ok_and(|kind| kind == b"Font");
        // A composite (Type0) font's name is its descendant's plus the CMap's
        // (`LibertinusSerif-Regular-Identity-H`); the descendant is counted.
        let composite = dict
            .get(b"Subtype")
            .and_then(lopdf::Object::as_name)
            .is_ok_and(|kind| kind == b"Type0");
        if !is_font || composite {
            continue;
        }
        let Ok(base) = dict.get(b"BaseFont").and_then(lopdf::Object::as_name) else {
            continue;
        };
        let base = String::from_utf8_lossy(base);
        let name = match base.split_once('+') {
            Some((tag, rest)) if tag.len() == 6 => rest.to_string(),
            _ => base.into_owned(),
        };
        names.insert(name);
    }
    Some(names.into_iter().collect())
}

/// The embedded fonts of a PDF that are not in the set. Empty is the answer a
/// page should give.
pub fn outside_the_set(pdf: &[u8]) -> Option<Vec<String>> {
    let ours = postscript_names();
    Some(
        embedded_in(pdf)?
            .into_iter()
            .filter(|name| !ours.contains(name))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_is_typst_s_defaults_and_not_new_cm10() {
        let names = postscript_names();
        assert_eq!(names.len(), FILES.len(), "one face per file: {names:?}");
        for expected in [
            "LibertinusSerif-Regular",
            "DejaVuSansMono",
            "NewCMMath-Regular",
        ] {
            assert!(
                names.iter().any(|name| name == expected),
                "{expected} is missing: {names:?}"
            );
        }
        assert!(
            !names.iter().any(|name| name.starts_with("NewCM10")),
            "NewCM10 is not in the set: {names:?}"
        );
        assert!(FILES.iter().all(|file| !file.file.starts_with("NewCM10")));
    }

    #[test]
    fn typst_s_own_embedded_fonts_are_off() {
        // With `typst-kit-embed-fonts` off, typst-assets is built without its
        // `fonts` feature and carries no font file at all.
        assert_eq!(typst_assets_fonts(), 0);
    }

    fn typst_assets_fonts() -> usize {
        typst_assets::fonts().count()
    }
}
