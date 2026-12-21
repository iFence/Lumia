use super::*;

// A DC-only progressive JFIF with odd edges, non-neutral chroma and a
// refinement scan. 145x21 covers ten MCUs per row, two rows, and the
// scalar tail of the reference decoder's SIMD color conversion.
fn fixture() -> Vec<u8> {
    let mut bytes = vec![
        0xff, 0xd8, 0xff, 0xe0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 2, 0, 0, 1, 0, 1, 0, 0,
    ];
    for id in 0..2 {
        bytes.extend([0xff, 0xdb, 0, 67, id]);
        bytes.extend([5 + id; 64]);
    }
    bytes.extend([
        0xff, 0xc2, 0, 17, 8, 0, 21, 0, 145, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1,
    ]);
    for id in 0..2 {
        // Code 0 followed by a 3-bit signed amplitude for each block.
        bytes.extend([0xff, 0xc4, 0, 20, id, 1]);
        bytes.extend([0; 15]);
        bytes.push(3);
    }
    bytes.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 0, 1]);
    for i in 0..20 {
        bytes.extend([0x42, 0x53, if i % 3 == 0 { 0x17 } else { 0x52 }]);
    }
    bytes.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 0, 0x10]);
    for _ in 0..5 {
        bytes.extend([0x5a, 0xff, 0, 0xb1]);
    }
    bytes.extend([0xff, 0xd9]);
    bytes
}

#[test]
fn compact_pixels_match_reference_idct_upsampling_and_color() {
    let jpeg = fixture();
    let token = DecodeCancellation::default();
    let decoded = decode(&jpeg, 145, 21, &token).unwrap();
    let mut reference = jpeg_decoder::Decoder::new(jpeg.as_slice());
    assert_eq!(reference.scale(1, 1).unwrap(), (19, 3));
    let rgb = reference.decode().unwrap();
    assert_eq!((decoded.width, decoded.height), (19, 3));
    assert_eq!(
        decoded.pixels_bgra8,
        crate::image::raster::rgb_to_bgra(&rgb, &token).unwrap()
    );
}

#[test]
fn unsupported_or_incomplete_scans_never_publish_a_frame() {
    let mut jpeg = fixture();
    let token = DecodeCancellation::default();
    for end in 0..jpeg.len() {
        assert!(decode(&jpeg[..end], 145, 21, &token).is_none());
    }
    assert!(decode(&jpeg, 144, 21, &token).is_none());
    assert!(decode(&jpeg, u32::MAX, u32::MAX, &token).is_none());
    let sampling = jpeg.iter().position(|&b| b == 0x22).unwrap();
    jpeg[sampling] = 0x11;
    assert!(decode(&jpeg, 145, 21, &token).is_none());
    token.cancel();
    assert!(decode(&fixture(), 145, 21, &token).is_none());
}
