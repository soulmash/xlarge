use super::{ByteRange, byte_range};

#[test]
fn one_range_is_read_and_a_bad_one_is_the_whole_file() {
    assert!(matches!(byte_range(None, 10), ByteRange::Whole));
    assert!(matches!(
        byte_range(Some("bytes=0-1,2-3"), 10),
        ByteRange::Whole
    ));
    assert!(matches!(
        byte_range(Some("bytes=nope"), 10),
        ByteRange::Whole
    ));
    assert!(matches!(
        byte_range(Some("units=0-1"), 10),
        ByteRange::Whole
    ));
    assert!(matches!(
        byte_range(Some("bytes=4-7"), 20),
        ByteRange::Part { start: 4, end: 7 }
    ));
    assert!(matches!(
        byte_range(Some("bytes=4-"), 10),
        ByteRange::Part { start: 4, end: 9 }
    ));
    assert!(matches!(
        byte_range(Some("bytes=-2"), 10),
        ByteRange::Part { start: 8, end: 9 }
    ));
    assert!(matches!(
        byte_range(Some("bytes=8-100"), 10),
        ByteRange::Part { start: 8, end: 9 }
    ));
    assert!(matches!(
        byte_range(Some("bytes=-0"), 10),
        ByteRange::Unsatisfiable
    ));
    assert!(matches!(
        byte_range(Some("bytes=10-12"), 10),
        ByteRange::Unsatisfiable
    ));
    assert!(matches!(
        byte_range(Some("bytes=5-4"), 10),
        ByteRange::Unsatisfiable
    ));
}
