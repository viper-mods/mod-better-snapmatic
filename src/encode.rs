//! Image encoding shared by screenshots and Snapmatic: lossless PNG (stored deflate blocks),
//! 24-bit BMP, and a nearest-neighbour downscale. Input is always top-down 32-bit BGRA.

use alloc::vec;
use alloc::vec::Vec;

const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if (c & 1) != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = make_crc32_table();

/// IEEE 802.3 CRC-32 (the PNG chunk checksum).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = CRC32_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// RFC 1950 Adler-32.
#[cfg(test)]
pub fn adler32(data: &[u8]) -> u32 {
    let (mut s1, mut s2) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= 65521;
        s2 %= 65521;
    }
    (s2 << 16) | s1
}

/// The checks every encoder shares: non-zero size and enough input bytes.
fn input_ok(width: u32, height: u32, bgra: &[u8]) -> Option<(usize, usize)> {
    if width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    (bgra.len() >= w.checked_mul(h)?.checked_mul(4)?).then_some((w, h))
}

/// A 24-bit RGB PNG: signature, `IHDR`, one `IDAT` of stored deflate blocks in a zlib stream,
/// `IEND`. Lossless and fast; files are about as large as a BMP.
pub fn encode_png_rgb(width: u32, height: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    const MAX_STORED_BLOCK: usize = 65535;
    const MOD_ADLER: u32 = 65521;
    let (w, h) = input_ok(width, height, bgra)?;

    // Each scanline: filter byte 0 (None) + RGB.
    let row_bytes = w.checked_mul(3)?.checked_add(1)?;
    let total_raw = row_bytes.checked_mul(h)?;
    let num_blocks = total_raw.div_ceil(MAX_STORED_BLOCK);
    let zlib_len = 2usize
        .checked_add(total_raw)?
        .checked_add(num_blocks.checked_mul(5)?)?
        .checked_add(4)?;
    if zlib_len > u32::MAX as usize {
        return None;
    }
    let mut out = Vec::with_capacity(8 + 25 + 12 + zlib_len + 12);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    // IHDR: 8-bit truecolor RGB, deflate, adaptive filtering, no interlace.
    out.extend_from_slice(&13u32.to_be_bytes());
    let ihdr = out.len();
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&[8, 2, 0, 0, 0]);
    let crc = crc32_ieee(&out[ihdr..]);
    out.extend_from_slice(&crc.to_be_bytes());

    // IDAT: zlib header (CMF 0x78, FLG 0x01), stored blocks, Adler-32.
    out.extend_from_slice(&(zlib_len as u32).to_be_bytes());
    let idat = out.len();
    out.extend_from_slice(b"IDAT");
    out.extend_from_slice(&[0x78, 0x01]);

    let mut remaining = total_raw;
    let mut block_left = 0usize;
    let (mut s1, mut s2, mut since_mod) = (1u32, 0u32, 0usize);
    let mut push = |out: &mut Vec<u8>, b: u8| {
        if block_left == 0 {
            let take = remaining.min(MAX_STORED_BLOCK);
            out.push(u8::from(take == remaining)); // BFINAL on the last block, BTYPE 00
            out.extend_from_slice(&(take as u16).to_le_bytes());
            out.extend_from_slice(&(!(take as u16)).to_le_bytes());
            block_left = take;
        }
        out.push(b);
        s1 += b as u32;
        s2 += s1;
        since_mod += 1;
        if since_mod == 5552 {
            s1 %= MOD_ADLER;
            s2 %= MOD_ADLER;
            since_mod = 0;
        }
        block_left -= 1;
        remaining -= 1;
    };
    for y in 0..h {
        push(&mut out, 0);
        let row = &bgra[y * w * 4..(y + 1) * w * 4];
        for px in row.as_chunks::<4>().0 {
            push(&mut out, px[2]);
            push(&mut out, px[1]);
            push(&mut out, px[0]);
        }
    }
    let adler = ((s2 % MOD_ADLER) << 16) | (s1 % MOD_ADLER);
    out.extend_from_slice(&adler.to_be_bytes());
    let crc = crc32_ieee(&out[idat..]);
    out.extend_from_slice(&crc.to_be_bytes());

    out.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
    Some(out)
}

/// An uncompressed bottom-up 24-bit Windows BMP (rows padded to 4 bytes).
pub fn encode_bmp_24(width: u32, height: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = input_ok(width, height, bgra)?;
    let raw_row = w.checked_mul(3)?;
    let stride = (raw_row + 3) & !3;
    let pixel_bytes = stride.checked_mul(h)?;
    let file_size = 54usize.checked_add(pixel_bytes)?;
    if file_size > u32::MAX as usize {
        return None;
    }
    let mut out = Vec::with_capacity(file_size);
    // BITMAPFILEHEADER
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (positive height: bottom-up)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        for px in bgra[y * w * 4..(y + 1) * w * 4].as_chunks::<4>().0 {
            out.extend_from_slice(&px[..3]);
        }
        out.resize(out.len() + (stride - raw_row), 0);
    }
    Some(out)
}

/// Scales an image down to at most `max_width` pixels wide (aspect kept, nearest neighbour).
/// `max_width == 0` or a narrower image returns it unchanged.
pub fn downscale_bgra(width: u32, height: u32, bgra: &[u8], max_width: u32) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h) = input_ok(width, height, bgra)?;
    if max_width == 0 || width <= max_width {
        return Some((width, height, bgra[..w * h * 4].to_vec()));
    }
    let new_w = max_width;
    let new_h = ((height as u64 * new_w as u64) / width as u64).max(1) as u32;
    let mut out = vec![0u8; (new_w as usize).checked_mul(new_h as usize)?.checked_mul(4)?];
    for dy in 0..new_h as usize {
        let sy = (dy as u64 * height as u64 / new_h as u64) as usize;
        for dx in 0..new_w as usize {
            let sx = (dx as u64 * width as u64 / new_w as u64) as usize;
            let sp = (sy * w + sx) * 4;
            let dp = (dy * new_w as usize + dx) * 4;
            out[dp..dp + 4].copy_from_slice(&bgra[sp..sp + 4]);
        }
    }
    Some((new_w, new_h, out))
}
