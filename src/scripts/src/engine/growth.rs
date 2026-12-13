//! Guarded copies of the string and array words that would build a value before measuring it.

use super::*;

use rhai::{Array, Dynamic, Engine, EvalAltResult, ImmutableString, NativeCallContext, Position};

/// Rhai builds a `replace` / `split("")` / `pad` result, and an array `+` /
/// `append` / `splice`, before it measures that result. A script can ask for
/// a terabyte that way. These copies measure first and refuse with
/// [`EvalAltResult::ErrorDataTooLarge`], which is not catchable, so the run stops.
///
/// The same replacements refuse a value nested past the run's depth cap.
/// Rhai's own `==` walks by calling `==` again, one native frame per level
/// (`array_basic.rs`, `map_basic.rs`, measured on rhai 1.27.0), which overflowed
/// the script stack. `!=` calls that `==` directly, so it is replaced too.
pub(super) fn guard_growth(engine: &mut Engine) {
    engine
        .register_fn("replace", replace_str)
        .register_fn("replace", replace_str_with_char)
        .register_fn("replace", replace_char_with_str)
        .register_fn("replace", replace_char)
        .register_fn("split", split_str)
        .register_fn("split", split_char)
        .register_fn("split", splitn_str)
        .register_fn("split", splitn_char)
        .register_fn("split_rev", rsplit_str)
        .register_fn("split_rev", rsplit_char)
        .register_fn("split_rev", rsplitn_str)
        .register_fn("split_rev", rsplitn_char)
        .register_fn("to_chars", to_chars)
        .register_fn("pad", pad_char)
        .register_fn("pad", pad_str)
        .register_fn("pad", pad_array)
        .register_fn("print", print_array)
        .register_fn("to_string", to_string_array)
        .register_fn("debug", debug_array)
        .register_fn("to_debug", to_debug_array)
        .register_fn("print", print_map)
        .register_fn("to_string", to_string_map)
        .register_fn("debug", debug_map)
        .register_fn("to_debug", to_debug_map)
        .register_fn("+", concat_arrays)
        .register_fn("+=", append_arrays)
        .register_fn("append", append_arrays)
        .register_fn("splice", splice_at)
        .register_fn("splice", splice_range)
        .register_fn("splice", splice_range_inclusive)
        .register_fn("push", push_array)
        .register_fn("insert", insert_array)
        .register_fn("set", set_array)
        .register_fn("set", set_map)
        .register_fn("mixin", mixin_maps)
        .register_fn("+=", mixin_maps)
        .register_fn("+", merge_maps)
        .register_fn("fill_with", fill_maps)
        .register_fn("==", arrays_eq)
        .register_fn("!=", arrays_ne)
        .register_fn("==", maps_eq)
        .register_fn("!=", maps_ne);
}

pub(super) fn too_large(what: &str) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorDataTooLarge(
        what.to_string(),
        Position::NONE,
    ))
}

pub(super) fn refuse(
    ctx: &NativeCallContext,
    arrays: usize,
    maps: usize,
    bytes: usize,
) -> std::result::Result<(), Box<EvalAltResult>> {
    let engine = ctx.engine();
    if engine.max_array_size() > 0 && arrays > engine.max_array_size() {
        return Err(too_large("Size of array/BLOB"));
    }
    if engine.max_map_size() > 0 && maps > engine.max_map_size() {
        return Err(too_large("Size of object map"));
    }
    if engine.max_string_size() > 0 && bytes > engine.max_string_size() {
        return Err(too_large("Length of string"));
    }
    Ok(())
}

/// Bytes `string.replace(find, sub)` would allocate. An empty `find` is
/// inserted at every character boundary, including both ends.
pub(super) fn replaced_len(string: &str, find: &str, sub: &str) -> usize {
    if string.is_empty() {
        return 0;
    }
    if find.is_empty() {
        let inserts = string.chars().count().saturating_add(1);
        return string
            .len()
            .saturating_add(sub.len().saturating_mul(inserts));
    }
    let matches = string.matches(find).count();
    string
        .len()
        .saturating_sub(find.len().saturating_mul(matches))
        .saturating_add(sub.len().saturating_mul(matches))
}

fn replace_in(
    ctx: &NativeCallContext,
    string: &mut ImmutableString,
    find: &str,
    sub: &str,
) -> std::result::Result<(), Box<EvalAltResult>> {
    if string.is_empty() {
        return Ok(());
    }
    refuse(ctx, 0, 0, replaced_len(string, find, sub))?;
    *string = string.replace(find, sub).into();
    Ok(())
}

fn replace_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    find: &str,
    sub: &str,
) -> std::result::Result<(), Box<EvalAltResult>> {
    replace_in(&ctx, string, find, sub)
}

fn replace_str_with_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    find: &str,
    sub: char,
) -> std::result::Result<(), Box<EvalAltResult>> {
    replace_in(&ctx, string, find, sub.encode_utf8(&mut [0; 4]))
}

fn replace_char_with_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    find: char,
    sub: &str,
) -> std::result::Result<(), Box<EvalAltResult>> {
    replace_in(&ctx, string, find.encode_utf8(&mut [0; 4]), sub)
}

fn replace_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    find: char,
    sub: char,
) -> std::result::Result<(), Box<EvalAltResult>> {
    replace_in(
        &ctx,
        string,
        find.encode_utf8(&mut [0; 4]),
        sub.encode_utf8(&mut [0; 4]),
    )
}

fn split_checked<'a, F, I>(
    ctx: &NativeCallContext,
    mut parts: F,
) -> std::result::Result<Array, Box<EvalAltResult>>
where
    F: FnMut() -> I,
    I: Iterator<Item = &'a str>,
{
    let count = parts().count();
    refuse(ctx, count, 0, 0)?;
    Ok(parts()
        .map(|piece| Dynamic::from(piece.to_owned()))
        .collect())
}

fn segments_of(n: i64) -> usize {
    if n <= 1 {
        1
    } else {
        usize::try_from(n).unwrap_or(usize::MAX)
    }
}

fn split_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: &str,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    split_checked(&ctx, || string.split(delim))
}

fn split_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: char,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    split_checked(&ctx, || string.split(delim))
}

fn splitn_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: &str,
    segments: i64,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    let n = segments_of(segments);
    split_checked(&ctx, || string.splitn(n, delim))
}

fn splitn_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: char,
    segments: i64,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    let n = segments_of(segments);
    split_checked(&ctx, || string.splitn(n, delim))
}

fn rsplit_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: &str,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    split_checked(&ctx, || string.rsplit(delim))
}

fn rsplit_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: char,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    split_checked(&ctx, || string.rsplit(delim))
}

fn rsplitn_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: &str,
    segments: i64,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    let n = segments_of(segments);
    split_checked(&ctx, || string.rsplitn(n, delim))
}

fn rsplitn_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    delim: char,
    segments: i64,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    let n = segments_of(segments);
    split_checked(&ctx, || string.rsplitn(n, delim))
}

fn to_chars(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    refuse(&ctx, string.chars().count(), 0, 0)?;
    Ok(string.chars().map(Dynamic::from).collect())
}

/// Bytes a pad would add. `None` means the padding is empty, which would
/// otherwise spin inside the native call: there is nothing to add, so the
/// string stays as it is.
pub(super) fn padded_len(string: &str, len_chars: usize, padding: &str) -> Option<usize> {
    let have = string.chars().count();
    if len_chars <= have {
        return Some(string.len());
    }
    let pad_chars = padding.chars().count();
    if pad_chars == 0 {
        return None;
    }
    let need = len_chars - have;
    let full = need / pad_chars;
    let rem = need % pad_chars;
    let rem_bytes = padding.chars().take(rem).map(char::len_utf8).sum();
    Some(
        string
            .len()
            .saturating_add(padding.len().saturating_mul(full))
            .saturating_add(rem_bytes),
    )
}

fn apply_pad(string: &str, len_chars: usize, padding: &str) -> String {
    let mut out = String::new();
    out.push_str(string);
    let pad_chars = padding.chars().count();
    if pad_chars == 0 {
        return out;
    }
    let mut have = string.chars().count();
    while have < len_chars {
        if have + pad_chars <= len_chars {
            out.push_str(padding);
            have += pad_chars;
        } else {
            for ch in padding.chars().take(len_chars - have) {
                out.push(ch);
            }
            break;
        }
    }
    out
}

fn pad_with(
    ctx: &NativeCallContext,
    string: &mut ImmutableString,
    len: i64,
    padding: &str,
) -> std::result::Result<(), Box<EvalAltResult>> {
    if len <= 0 {
        return Ok(());
    }
    let Ok(len) = usize::try_from(len) else {
        return Err(too_large("Length of string"));
    };
    match padded_len(string, len, padding) {
        None => Ok(()),
        Some(bytes) => {
            refuse(ctx, 0, 0, bytes)?;
            *string = apply_pad(string, len, padding).into();
            Ok(())
        }
    }
}

fn pad_char(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    len: i64,
    padding: char,
) -> std::result::Result<(), Box<EvalAltResult>> {
    pad_with(&ctx, string, len, padding.encode_utf8(&mut [0; 4]))
}

fn pad_str(
    ctx: NativeCallContext,
    string: &mut ImmutableString,
    len: i64,
    padding: &str,
) -> std::result::Result<(), Box<EvalAltResult>> {
    pad_with(&ctx, string, len, padding)
}
