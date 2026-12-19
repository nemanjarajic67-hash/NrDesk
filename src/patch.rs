//! A bit per pixel followed by the exact replacement BGRA values.
//! Unmodified pixels never get copied into a separate decoded frame.
use std::io;
pub const TAG: u32 = 1 << 31;
pub fn pack(old: &[u8], new: &[u8], out: &mut Vec<u8>) {
    let n = new.len().div_ceil(32);
    out.clear();
    out.resize(n, 0);
    for (i, (a, b)) in old.chunks(32).zip(new.chunks(32)).enumerate() {
        if a == b {
            continue;
        }
        let mut mask = 0;
        for (bit, (x, y)) in a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .enumerate()
        {
            if x != y {
                mask |= 1 << bit;
                out.extend_from_slice(y);
            }
        }
        out[i] = mask;
    }
}
pub fn apply(pixels: &mut [u8], data: &[u8]) -> io::Result<()> {
    let bytes = pixels.len().div_ceil(32);
    if data.len() < bytes {
        return Err(io::Error::other("Missing patch mask"));
    }
    let (mask, values) = data.split_at(bytes);
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("popcnt") {
        // Both the input and output lengths are checked in the vector routine.
        return unsafe { vector(pixels, mask, values) };
    }
    simple(pixels, mask, values)
}
fn simple(pixels: &mut [u8], mask: &[u8], values: &[u8]) -> io::Result<()> {
    let (words, tail) = values.as_chunks::<4>();
    let mut src = words.iter();
    for (chunk, &bits) in pixels.chunks_mut(32).zip(mask) {
        if bits == 0 {
            continue;
        }
        for (k, dst) in chunk.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if bits & (1 << k) != 0 {
                dst.copy_from_slice(
                    src.next()
                        .ok_or_else(|| io::Error::other("Truncated patch"))?,
                );
            }
        }
    }
    if !tail.is_empty() || src.len() != 0 {
        return Err(io::Error::other("Unexpected patch data"));
    }
    Ok(())
}
#[cfg(target_arch = "x86_64")]
const fn indices() -> [[i32; 8]; 256] {
    let mut table = [[0; 8]; 256];
    let mut m = 0;
    while m < 256 {
        let mut j = 0;
        let mut pos = 0;
        while j < 8 {
            if m & (1 << j) != 0 {
                table[m][j] = i32::MIN | pos;
                pos += 1;
            }
            j += 1;
        }
        m += 1;
    }
    table
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,popcnt")]
unsafe fn vector(pixels: &mut [u8], mask: &[u8], values: &[u8]) -> io::Result<()> {
    use std::arch::x86_64::*;
    static TABLE: [[i32; 8]; 256] = indices();
    let mut offset = 0;
    // Validate four groups with one bounds check. Skip whole runs of
    // unchanged pixels and use straight copies for opaque replacements.
    for (group, bits) in mask.chunks(4).enumerate() {
        let i = group * 4;
        if bits.len() != 4 || i * 32 + 128 > pixels.len() || offset + 128 > values.len() {
            return simple(&mut pixels[i * 32..], &mask[i..], &values[offset..]);
        }
        let code = u32::from_le_bytes(bits.try_into().unwrap());
        if code == 0 {
            continue;
        }
        if code == u32::MAX {
            pixels[i * 32..i * 32 + 128].copy_from_slice(&values[offset..offset + 128]);
            offset += 128;
            continue;
        }
        for j in 0..4 {
            let m = ((code >> (8 * j)) & 255) as usize;
            let idx = _mm256_loadu_si256(TABLE[m].as_ptr().cast());
            let packed = _mm256_loadu_si256(values.as_ptr().add(offset).cast());
            let color = _mm256_permutevar8x32_epi32(packed, idx);
            _mm256_maskstore_epi32(pixels.as_mut_ptr().add((i + j) * 32).cast(), idx, color);
            offset += m.count_ones() as usize * 4;
        }
    }
    if offset != values.len() {
        return Err(io::Error::other("Unexpected pixel data"));
    }
    Ok(())
}
#[test]
fn all_masks() {
    let mut old = vec![0; 32 * 256 + 12];
    let mut new = old.clone();
    for (i, p) in new.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if (i / 8) & (1 << (i % 8)) != 0 {
            p.copy_from_slice(&(i as u32 + 1).to_le_bytes());
        }
    }
    *new.last_mut().unwrap() = 42;
    let mut v = vec![];
    pack(&old, &new, &mut v);
    apply(&mut old, &v).unwrap();
    assert_eq!(old, new);
    v.pop();
    assert!(apply(&mut old, &v).is_err());
}

#[test]
fn rejects_malformed_changes() {
    let mut frame = [0; 96];
    assert!(apply(&mut frame, &[255, 255, 255]).is_err());
    assert!(apply(&mut frame, &[0, 0]).is_err());
    assert!(apply(&mut frame, &[1, 0, 0, 1, 2, 3]).is_err());
    let mut extra = vec![0; 3];
    extra.extend([0; 48]);
    assert!(apply(&mut frame, &extra).is_err());
}

#[test]
fn full_sparse_and_partial_groups() {
    let mut pixels = vec![0; 128 * 4 + 12];
    let mut target = pixels.clone();
    target[..128].fill(255);
    target[256..384].fill(23);
    target[388] = 44;
    let mut packed = vec![];
    pack(&pixels, &target, &mut packed);
    apply(&mut pixels, &packed).unwrap();
    assert_eq!(pixels, target);
    for n in [0, 1, 17, 32, 128, packed.len() - 1] {
        assert!(apply(&mut pixels, &packed[..n]).is_err());
    }
}
