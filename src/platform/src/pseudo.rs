//! The `en-XA` pseudo-locale (spec 210, Design 10, part 10).
//!
//! English is accented, padded by 40 % of its length and wrapped in brackets,
//! so a screen that has not been translated is still readable as "not English".
//! Everything inside braces — a `{name}` placeholder or a whole ICU plural or
//! select block, nested braces included — is copied byte for byte: the test
//! dictionaries read the placeholders of the message and of its pseudo-locale
//! and require the same names.

/// The fixed accent table: every ASCII letter, lower and upper case.
const ACCENTS: [(char, char); 52] = [
    ('a', 'á'),
    ('b', 'ƀ'),
    ('c', 'ç'),
    ('d', 'ď'),
    ('e', 'é'),
    ('f', 'ƒ'),
    ('g', 'ğ'),
    ('h', 'ĥ'),
    ('i', 'í'),
    ('j', 'ĵ'),
    ('k', 'ķ'),
    ('l', 'ĺ'),
    ('m', 'ḿ'),
    ('n', 'ñ'),
    ('o', 'ö'),
    ('p', 'ṕ'),
    ('q', 'ɋ'),
    ('r', 'ŕ'),
    ('s', 'ş'),
    ('t', 'ť'),
    ('u', 'ü'),
    ('v', 'ṽ'),
    ('w', 'ŵ'),
    ('x', 'ẋ'),
    ('y', 'ý'),
    ('z', 'ž'),
    ('A', 'Á'),
    ('B', 'Ɓ'),
    ('C', 'Ç'),
    ('D', 'Ď'),
    ('E', 'É'),
    ('F', 'Ƒ'),
    ('G', 'Ğ'),
    ('H', 'Ĥ'),
    ('I', 'Í'),
    ('J', 'Ĵ'),
    ('K', 'Ķ'),
    ('L', 'Ĺ'),
    ('M', 'Ḿ'),
    ('N', 'Ñ'),
    ('O', 'Ö'),
    ('P', 'Ṕ'),
    ('Q', 'Ɋ'),
    ('R', 'Ŕ'),
    ('S', 'Ş'),
    ('T', 'Ť'),
    ('U', 'Ü'),
    ('V', 'Ṽ'),
    ('W', 'Ŵ'),
    ('X', 'Ẋ'),
    ('Y', 'Ý'),
    ('Z', 'Ž'),
];

/// The filler that makes a pseudo-locale message longer than its English.
const FILLER: char = '·';

/// English text as `en-XA`: accented outside braces, padded by 40 % of its
/// length (rounded up) and wrapped in `[` and `]`.
///
/// A `{...}` group is copied byte for byte, including the outer braces and any
/// braces nested inside it. A `{` with no closing brace is copied to the end,
/// so a malformed message is not lost or made to panic.
pub fn en_xa(message: &str) -> String {
    let mut text = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(open) = rest.find('{') {
        text.push_str(&accent(&rest[..open]));
        let group = &rest[open..];
        let Some(end) = closing_brace(group) else {
            text.push_str(group);
            rest = "";
            break;
        };
        text.push_str(&group[..=end]);
        rest = &group[end + 1..];
    }
    text.push_str(&accent(rest));

    let pad = (message.chars().count() * 2).div_ceil(5);
    let mut out = String::with_capacity(text.len() + pad + 2);
    out.push('[');
    out.push_str(&text);
    out.extend(std::iter::repeat_n(FILLER, pad));
    out.push(']');
    out
}

/// The index of the `}` that closes the `{` at byte 0, counting nested braces.
fn closing_brace(group: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, character) in group.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// Accents every ASCII letter; every other character is left as it is.
fn accent(text: &str) -> String {
    text.chars()
        .map(|character| {
            ACCENTS
                .iter()
                .find_map(|(from, to)| (*from == character).then_some(*to))
                .unwrap_or(character)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::en_xa;

    #[test]
    fn plain_text_is_accented_padded_and_bracketed() {
        assert_eq!(en_xa("Hello"), "[Ĥéĺĺö··]");
    }

    #[test]
    fn a_placeholder_is_kept_whole() {
        let out = en_xa("Hello {name}!");
        assert!(out.contains("{name}"), "the placeholder is copied: {out}");
        assert_eq!(
            out.matches('{').count(),
            1,
            "no second brace group is added: {out}"
        );
        assert!(out.contains('!'), "text outside the brace is kept: {out}");
    }

    #[test]
    fn an_icu_plural_is_kept_whole() {
        let block = "{count, plural, one {# item} other {# items}}";
        let out = en_xa(block);
        assert!(
            out.starts_with(&format!("[{block}")),
            "the ICU block is copied first: {out}"
        );
        assert!(out.ends_with(']'), "the brackets close the message: {out}");
    }

    #[test]
    fn nested_braces_are_kept_whole() {
        let block = "{outer {inner} done}";
        let out = en_xa(&format!("Before {block} after"));
        assert!(out.contains(block), "the nested block is copied: {out}");
        assert!(
            out.contains("Ɓéƒöŕé"),
            "the text before the block is accented: {out}"
        );
    }

    #[test]
    fn an_empty_message_is_two_brackets() {
        assert_eq!(en_xa(""), "[]");
    }

    #[test]
    fn turkish_letters_are_left_as_they_are() {
        let turkish = "çğıİöşüÇĞÖŞÜ";
        let out = en_xa(turkish);
        assert!(
            out.contains(turkish),
            "no Turkish letter is accented: {out}"
        );
    }

    #[test]
    fn the_result_is_at_least_one_and_four_tenths_long() {
        for message in ["Hi", "Hello", "A longer sentence here.", "Hello {name}!"] {
            let out = en_xa(message);
            let before = message.chars().count();
            let after = out.chars().count();
            assert!(
                after * 10 >= before * 14,
                "{message:?} is {after} chars, not 1.4× its {before}"
            );
        }
    }
}
