use crate::DecodeCancellation;

// Match the rounding of jpeg-decoder 0.3's YCbCr conversion. Its SSSE3
// kernel processes complete groups of eight except for the last group;
// the scalar tail (and non-SIMD builds) uses 20 fractional bits.
fn vector_width(width: usize) -> usize {
    #[cfg(any(target_arch = "x86_64", target_arch = "x86"))]
    if std::is_x86_feature_detected!("ssse3") {
        return (width / 8).saturating_sub(1) * 8;
    }
    0
}

fn bgra(y: u8, cb: i32, cr: i32, vector: bool) -> [u8; 4] {
    let cb = cb - 128;
    let cr = cr - 128;
    let (red, green, blue) = if vector {
        let scaled = |value: i32, factor: i32| (value * factor + 256) >> 9;
        (
            (scaled(cr, 45941) + 32) >> 6,
            (32 - scaled(cb, 11276) - scaled(cr, 23401)) >> 6,
            (scaled(cb, 58065) + 32) >> 6,
        )
    } else {
        let fixed = |factor: f32| (factor * 1048576.0 + 0.5) as i32;
        (
            (524288 + fixed(1.402) * cr) >> 20,
            (524288 - fixed(0.34414) * cb - fixed(0.71414) * cr) >> 20,
            (524288 + fixed(1.772) * cb) >> 20,
        )
    };
    let channel = |delta: i32| (i32::from(y) + delta).clamp(0, 255) as u8;
    [channel(blue), channel(green), channel(red), 255]
}

pub(super) fn render(
    blocks: &[[u8; 6]],
    width: usize,
    height: usize,
    cancellation: &DecodeCancellation,
) -> Option<Vec<u8>> {
    let cols = width.div_ceil(2);
    let vector_end = vector_width(width);
    let mut pixels = vec![0; width * height * 4];
    for (y, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
        if cancellation.is_cancelled() {
            return None;
        }
        let near = y / 2;
        let far = if y % 2 == 0 {
            near.saturating_sub(1)
        } else {
            (near + 1).min(height.div_ceil(2) - 1)
        };
        let current = &blocks[near * cols..][..cols];
        let adjacent = &blocks[far * cols..][..cols];
        // Separable 3:1 interpolation of chroma, clamped at image edges.
        let vertical =
            |x: usize, c: usize| 3 * i32::from(current[x][c]) + i32::from(adjacent[x][c]);
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            let col = x / 2;
            let other = if x % 2 == 0 {
                col.saturating_sub(1)
            } else {
                (col + 1).min(cols - 1)
            };
            let chroma = |c| (3 * vertical(col, c) + vertical(other, c) + 8) >> 4;
            let luma = current[col][(y % 2) * 2 + x % 2];
            pixel.copy_from_slice(&bgra(luma, chroma(4), chroma(5), x < vector_end));
        }
    }
    Some(pixels)
}
