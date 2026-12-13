use super::*;

/// The headers' bytes in the layout of the core the crate is built for:
/// PostgreSQL's on a little-endian machine, or the Greenplum family's with
/// the feature `network-varlena`; a 4-byte header past 2^30 - 1 refused;
/// each size read back from its header.
#[test]
fn headers_in_the_layout_of_the_core() {
    #[cfg(not(feature = "network-varlena"))]
    {
        assert_eq!(short_header(1), 0x03);
        assert_eq!(short_header(127), 0xFF);
        assert_eq!(long_header(131), Some((131u32 << 2).to_le_bytes()));
        assert_eq!(long_header((1 << 30) - 1), Some([0xFC, 0xFF, 0xFF, 0xFF]));
    }
    #[cfg(feature = "network-varlena")]
    {
        assert_eq!(short_header(1), 0x81);
        assert_eq!(short_header(127), 0xFF);
        assert_eq!(long_header(131), Some([0, 0, 0, 131]));
        assert_eq!(long_header((1 << 30) - 1), Some([0x3F, 0xFF, 0xFF, 0xFF]));
    }
    assert_eq!(long_header(1 << 30), None);
    for size in 1..=127 {
        assert_eq!(short_size(short_header(size)), Some(size));
    }
    for size in [4, 131, (1 << 30) - 1] {
        let header = long_header(size).unwrap();
        assert_eq!(long_size(header), size);
        assert_eq!(short_size(header[0]), None, "a 4-byte header's first byte");
    }
}
