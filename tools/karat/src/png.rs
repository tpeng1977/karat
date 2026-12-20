//! A PNG writer with no dependencies: CRC-32, Adler-32 and *stored* deflate blocks.
//!
//! `tools/karat` must stay std-only (AGENTS.md rule 5), and a screenshot is not worth a
//! compression library. Stored blocks give a valid PNG that any reader opens; the file is
//! bigger than a real encoder would make it, and that is the whole trade.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
}

fn crc32(data: &[u8]) -> u32 {
    let t = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut impl Write, kind: &[u8; 4], data: &[u8]) -> io::Result<()> {
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(kind)?;
    out.write_all(data)?;
    let mut buf = Vec::with_capacity(4 + data.len());
    buf.extend_from_slice(kind);
    buf.extend_from_slice(data);
    out.write_all(&crc32(&buf).to_be_bytes())?;
    Ok(())
}

/// `rgb` is `w * h * 3` bytes, top row first.
pub fn write_rgb(path: &Path, w: u32, h: u32, rgb: &[u8]) -> io::Result<()> {
    let mut raw = Vec::with_capacity((w as usize * h as usize * 3) + h as usize);
    for y in 0..h as usize {
        raw.push(0u8); // filter: none
        let start = y * w as usize * 3;
        raw.extend_from_slice(&rgb[start..start + w as usize * 3]);
    }

    let mut z = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    z.extend_from_slice(&[0x78, 0x01]); // deflate, 32K window, no dictionary
    let mut i = 0;
    if raw.is_empty() {
        z.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    while i < raw.len() {
        let n = (raw.len() - i).min(65535);
        let last = i + n == raw.len();
        z.push(if last { 1 } else { 0 });
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[i..i + n]);
        i += n;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut f = BufWriter::new(File::create(path)?);
    f.write_all(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])?;
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit, truecolour, no interlace
    chunk(&mut f, b"IHDR", &ihdr)?;
    chunk(&mut f, b"IDAT", &z)?;
    chunk(&mut f, b"IEND", &[])?;
    f.flush()
}
