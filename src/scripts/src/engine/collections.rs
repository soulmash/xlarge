//! Guarded array and map writes, joins and comparisons.

use super::*;

use rhai::{Array, Dynamic, EvalAltResult, Map, NativeCallContext};

fn add_sizes(left: (usize, usize, usize), right: (usize, usize, usize)) -> (usize, usize, usize) {
    (
        left.0.saturating_add(right.0),
        left.1.saturating_add(right.1),
        left.2.saturating_add(right.2),
    )
}

pub(super) fn concat_arrays(
    ctx: NativeCallContext,
    left: Array,
    right: Array,
) -> std::result::Result<Array, Box<EvalAltResult>> {
    cap_array(&left)?;
    cap_array(&right)?;
    if right.is_empty() {
        return Ok(left);
    }
    if left.is_empty() {
        return Ok(right);
    }
    let (arrays, maps, bytes) = add_sizes(measure_array(&left), measure_array(&right));
    refuse(&ctx, arrays, maps, bytes)?;
    let mut out = left;
    out.extend(right);
    Ok(out)
}

pub(super) fn append_arrays(
    ctx: NativeCallContext,
    array: &mut Array,
    extra: Array,
) -> std::result::Result<(), Box<EvalAltResult>> {
    if extra.is_empty() {
        return Ok(());
    }
    cap_array(array)?;
    cap_array(&extra)?;
    let (arrays, maps, bytes) = add_sizes(measure_array(array), measure_array(&extra));
    refuse(&ctx, arrays, maps, bytes)?;
    if array.is_empty() {
        *array = extra;
    } else {
        array.extend(extra);
    }
    Ok(())
}

/// Same window as Rhai's own `splice`: a negative start counts from the end,
/// and a window past either end is cut back to the array.
#[must_use]
fn offset_len(length: usize, start: i64, len: i64) -> (usize, usize) {
    let start = if start < 0 {
        usize::try_from(start.unsigned_abs()).map_or(0, |abs| length - usize::min(abs, length))
    } else {
        // A non-negative start that does not fit, or that begins past the
        // end, is an empty window at the end. The conversion cannot fail in
        // the arm that uses it.
        match usize::try_from(start) {
            Ok(at) if at < length => at,
            _ => return (length, 0),
        }
    };
    let len = if len <= 0 {
        0
    } else {
        match usize::try_from(len) {
            Ok(n) if n <= length - start => n,
            _ => length - start,
        }
    };
    (start, len)
}

fn slice_measure(array: &Array, start: usize, len: usize) -> (usize, usize, usize) {
    let mut arrays: usize = 0;
    let mut maps: usize = 0;
    let mut bytes: usize = 0;
    for value in array.iter().skip(start).take(len) {
        arrays += 1;
        let (inner_arrays, inner_maps, inner_bytes) = measure(value);
        arrays += inner_arrays;
        maps += inner_maps;
        bytes += inner_bytes;
    }
    (arrays, maps, bytes)
}

fn sub_sizes(whole: (usize, usize, usize), gone: (usize, usize, usize)) -> (usize, usize, usize) {
    (
        whole.0.saturating_sub(gone.0),
        whole.1.saturating_sub(gone.1),
        whole.2.saturating_sub(gone.2),
    )
}

fn splice_apply(array: &mut Array, start: i64, len: i64, replace: Array) {
    if array.is_empty() {
        *array = replace;
        return;
    }
    let (start, len) = offset_len(array.len(), start, len);
    if start >= array.len() {
        array.extend(replace);
    } else {
        array.splice(start..start + len, replace);
    }
}

fn splice_checked(
    ctx: &NativeCallContext,
    array: &mut Array,
    start: i64,
    len: i64,
    replace: Array,
) -> std::result::Result<(), Box<EvalAltResult>> {
    cap_array(array)?;
    cap_array(&replace)?;
    let (from, remove) = if array.is_empty() {
        (0, 0)
    } else {
        offset_len(array.len(), start, len)
    };
    let kept = sub_sizes(measure_array(array), slice_measure(array, from, remove));
    let (arrays, maps, bytes) = add_sizes(kept, measure_array(&replace));
    refuse(ctx, arrays, maps, bytes)?;
    splice_apply(array, start, len, replace);
    Ok(())
}

pub(super) fn splice_at(
    ctx: NativeCallContext,
    array: &mut Array,
    start: i64,
    len: i64,
    replace: Array,
) -> std::result::Result<(), Box<EvalAltResult>> {
    splice_checked(&ctx, array, start, len, replace)
}

pub(super) fn splice_range(
    ctx: NativeCallContext,
    array: &mut Array,
    range: std::ops::Range<i64>,
    replace: Array,
) -> std::result::Result<(), Box<EvalAltResult>> {
    let start = range.start.max(0);
    let end = range.end.max(start);
    splice_checked(&ctx, array, start, end.saturating_sub(start), replace)
}

pub(super) fn splice_range_inclusive(
    ctx: NativeCallContext,
    array: &mut Array,
    range: std::ops::RangeInclusive<i64>,
    replace: Array,
) -> std::result::Result<(), Box<EvalAltResult>> {
    let start = (*range.start()).max(0);
    let end = (*range.end()).max(start);
    splice_checked(
        &ctx,
        array,
        start,
        end.saturating_sub(start).saturating_add(1),
        replace,
    )
}

pub(super) fn push_array(
    array: &mut Array,
    item: Dynamic,
) -> std::result::Result<(), Box<EvalAltResult>> {
    cap_placed(&item)?;
    array.push(item);
    Ok(())
}

pub(super) fn insert_array(
    array: &mut Array,
    index: i64,
    item: Dynamic,
) -> std::result::Result<(), Box<EvalAltResult>> {
    cap_placed(&item)?;
    if array.is_empty() {
        array.push(item);
        return Ok(());
    }
    let (index, _) = offset_len(array.len(), index, 0);
    if index >= array.len() {
        array.push(item);
    } else {
        array.insert(index, item);
    }
    Ok(())
}

pub(super) fn set_array(
    array: &mut Array,
    index: i64,
    value: Dynamic,
) -> std::result::Result<(), Box<EvalAltResult>> {
    if array.is_empty() {
        return Ok(());
    }
    let (index, _) = offset_len(array.len(), index, 0);
    if index >= array.len() {
        return Ok(());
    }
    cap_placed(&value)?;
    array[index] = value;
    Ok(())
}

pub(super) fn set_map(
    map: &mut Map,
    property: &str,
    value: Dynamic,
) -> std::result::Result<(), Box<EvalAltResult>> {
    cap_placed(&value)?;
    match map.get_mut(property) {
        Some(slot) => *slot = value,
        None => {
            map.insert(property.into(), value);
        }
    }
    Ok(())
}

pub(super) fn mixin_maps(map: &mut Map, extra: Map) -> std::result::Result<(), Box<EvalAltResult>> {
    cap_map(map)?;
    cap_map(&extra)?;
    if extra.is_empty() {
        return Ok(());
    }
    map.extend(extra);
    Ok(())
}

pub(super) fn merge_maps(left: Map, right: Map) -> std::result::Result<Map, Box<EvalAltResult>> {
    cap_map(&left)?;
    cap_map(&right)?;
    if right.is_empty() {
        return Ok(left);
    }
    if left.is_empty() {
        return Ok(right);
    }
    let mut left = left;
    left.extend(right);
    Ok(left)
}

pub(super) fn fill_maps(map: &mut Map, extra: Map) -> std::result::Result<(), Box<EvalAltResult>> {
    cap_map(map)?;
    cap_map(&extra)?;
    if extra.is_empty() {
        return Ok(());
    }
    if map.is_empty() {
        *map = extra;
        return Ok(());
    }
    for (key, value) in extra {
        map.entry(key).or_insert(value);
    }
    Ok(())
}

/// Compare two values without calling back into `==` for an array or a map.
/// Those calls are the frames that overflowed the script stack.
fn values_eq(
    ctx: &NativeCallContext,
    left: &Dynamic,
    right: &Dynamic,
    depth: usize,
    limit: usize,
) -> std::result::Result<bool, Box<EvalAltResult>> {
    if depth > limit {
        return Err(too_deep(Walk::Depth));
    }
    if left.is_array() && right.is_array() {
        let Ok(left) = left.as_array_ref() else {
            return Ok(false);
        };
        let Ok(right) = right.as_array_ref() else {
            return Ok(false);
        };
        if left.len() != right.len() {
            return Ok(false);
        }
        for (one, other) in left.iter().zip(right.iter()) {
            if !values_eq(ctx, one, other, depth + 1, limit)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if left.is_map() && right.is_map() {
        let Ok(left) = left.as_map_ref() else {
            return Ok(false);
        };
        let Ok(right) = right.as_map_ref() else {
            return Ok(false);
        };
        if left.len() != right.len() {
            return Ok(false);
        }
        for (key, value) in left.iter() {
            match right.get(key) {
                Some(other) => {
                    if !values_eq(ctx, value, other, depth + 1, limit)? {
                        return Ok(false);
                    }
                }
                None => return Ok(false),
            }
        }
        return Ok(true);
    }
    if left.is_array() || right.is_array() || left.is_map() || right.is_map() {
        return Ok(false);
    }
    native_eq(ctx, left, right)
}

fn native_eq(
    ctx: &NativeCallContext,
    left: &Dynamic,
    right: &Dynamic,
) -> std::result::Result<bool, Box<EvalAltResult>> {
    let left_type = left.type_id();
    let right_type = right.type_id();
    let mut left = left.clone();
    let mut right = right.clone();
    match ctx.call_native_fn_raw("==", true, &mut [&mut left, &mut right]) {
        Ok(value) => Ok(value.as_bool().unwrap_or(false)),
        Err(err) => match err.as_ref() {
            EvalAltResult::ErrorFunctionNotFound(sig, ..) if sig.starts_with("==") => {
                if left_type == right_type {
                    Err(err)
                } else {
                    Ok(false)
                }
            }
            _ => Err(err),
        },
    }
}

pub(super) fn arrays_eq(
    ctx: NativeCallContext,
    left: &mut Array,
    right: Array,
) -> std::result::Result<bool, Box<EvalAltResult>> {
    if left.len() != right.len() {
        return Ok(false);
    }
    let limit = depth_cap();
    for (one, other) in left.iter().zip(right.iter()) {
        if !values_eq(&ctx, one, other, 1, limit)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn arrays_ne(
    ctx: NativeCallContext,
    left: &mut Array,
    right: Array,
) -> std::result::Result<bool, Box<EvalAltResult>> {
    arrays_eq(ctx, left, right).map(|equal| !equal)
}

pub(super) fn maps_eq(
    ctx: NativeCallContext,
    left: &mut Map,
    right: Map,
) -> std::result::Result<bool, Box<EvalAltResult>> {
    if left.len() != right.len() {
        return Ok(false);
    }
    let limit = depth_cap();
    for (key, value) in left.iter() {
        match right.get(key) {
            Some(other) => {
                if !values_eq(&ctx, value, other, 1, limit)? {
                    return Ok(false);
                }
            }
            None => return Ok(false),
        }
    }
    Ok(true)
}

pub(super) fn maps_ne(
    ctx: NativeCallContext,
    left: &mut Map,
    right: Map,
) -> std::result::Result<bool, Box<EvalAltResult>> {
    maps_eq(ctx, left, right).map(|equal| !equal)
}
