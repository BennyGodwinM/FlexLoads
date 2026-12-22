//! The icon resource of the Windows programs, written by their build scripts.
//!
//! The logo is drawn in code, and this module packs it into an x86-64 COFF object with one
//! `.rsrc` section, which the linker takes like any other object. No resource compiler
//! (`rc.exe`, `windres`) is involved.

use crate::logo;

/// Icon sizes in pixels.
const SIZES: [usize; 4] = [16, 32, 48, 256];
const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
/// US English.
const LANGUAGE: u32 = 0x0409;
/// Marks a directory entry that points at another directory.
const SUBDIRECTORY: u32 = 0x8000_0000;
const IMAGE_REL_AMD64_ADDR32NB: u16 = 3;

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// One icon image as in an .ico file: header, 32-bit colour rows and the AND mask.
fn image(n: usize) -> Vec<u8> {
    let rgba = logo::rgba(n);
    let mask_row = (n + 31) / 32 * 4;
    let mut out = Vec::with_capacity(40 + n * n * 4 + mask_row * n);
    // BITMAPINFOHEADER; the height counts the colour image and the mask.
    put32(&mut out, 40);
    put32(&mut out, n as u32);
    put32(&mut out, 2 * n as u32);
    put16(&mut out, 1);
    put16(&mut out, 32);
    out.resize(40, 0);
    // Pixel rows bottom-up, blue first.
    for row in rgba.chunks_exact(n * 4).rev() {
        for p in row.chunks_exact(4) {
            out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    // A set mask bit means the pixel is transparent.
    for row in rgba.chunks_exact(n * 4).rev() {
        let mut bits = vec![0u8; mask_row];
        for (x, p) in row.chunks_exact(4).enumerate() {
            if p[3] == 0 {
                bits[x / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&bits);
    }
    out
}

/// The list of the images, which is what Explorer looks up.
fn group(images: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    put16(&mut out, 0);
    put16(&mut out, 1);
    put16(&mut out, images.len() as u16);
    for (i, (&n, data)) in SIZES.iter().zip(images).enumerate() {
        // A width or height of 256 is written as 0.
        out.extend_from_slice(&[n as u8, n as u8, 0, 0]);
        put16(&mut out, 1);
        put16(&mut out, 32);
        put32(&mut out, data.len() as u32);
        put16(&mut out, i as u16 + 1);
    }
    out
}

/// A resource directory with numbered entries, given as (id, offset) in ascending id order.
fn directory(out: &mut Vec<u8>, entries: &[(u32, u32)]) {
    out.resize(out.len() + 12, 0);
    put16(out, 0);
    put16(out, entries.len() as u16);
    for &(id, offset) in entries {
        put32(out, id);
        put32(out, offset);
    }
}

/// Contents of the `.rsrc` section, and the offsets of the fields that need relocating.
fn section() -> (Vec<u8>, Vec<u32>) {
    let images: Vec<Vec<u8>> = SIZES.iter().map(|&n| image(n)).collect();
    let count = images.len() as u32;
    let group = group(&images);

    // Layout: root, the two type directories, one language directory per resource, one data
    // entry per resource, then the data. A directory takes 16 bytes plus 8 per entry.
    let resources = count + 1;
    let icon_type = 16 + 2 * 8;
    let group_type = icon_type + 16 + count * 8;
    let languages = group_type + 16 + 8;
    let data_entries = languages + resources * 24;

    let mut out = Vec::new();
    directory(&mut out, &[(RT_ICON, SUBDIRECTORY | icon_type), (RT_GROUP_ICON, SUBDIRECTORY | group_type)]);
    let icons: Vec<(u32, u32)> = (0..count).map(|i| (i + 1, SUBDIRECTORY | (languages + i * 24))).collect();
    directory(&mut out, &icons);
    directory(&mut out, &[(1, SUBDIRECTORY | (languages + count * 24))]);
    for i in 0..resources {
        directory(&mut out, &[(LANGUAGE, data_entries + i * 16)]);
    }

    let mut blobs: Vec<&[u8]> = images.iter().map(Vec::as_slice).collect();
    blobs.push(&group);
    let align = |v: u32| (v + 7) & !7;
    let mut at = align(data_entries + resources * 16);
    let mut relocations = Vec::new();
    for blob in &blobs {
        relocations.push(out.len() as u32);
        put32(&mut out, at);
        put32(&mut out, blob.len() as u32);
        put32(&mut out, 0);
        put32(&mut out, 0);
        at = align(at + blob.len() as u32);
    }
    for blob in &blobs {
        out.resize(align(out.len() as u32) as usize, 0);
        out.extend_from_slice(blob);
    }
    out.resize(align(out.len() as u32) as usize, 0);
    (out, relocations)
}

/// An x86-64 COFF object that holds the logo as the program's icon (group id 1).
pub fn icon_object() -> Vec<u8> {
    let (data, relocations) = section();
    let data_at = 20 + 40;
    let relocations_at = data_at + data.len() as u32;
    let symbols_at = relocations_at + relocations.len() as u32 * 10;
    let mut out = Vec::new();
    // File header: machine, one section, no time stamp, the symbol and its auxiliary record.
    put16(&mut out, 0x8664);
    put16(&mut out, 1);
    put32(&mut out, 0);
    put32(&mut out, symbols_at);
    put32(&mut out, 2);
    put32(&mut out, 0);
    // Section header: readable initialised data, aligned to 4 bytes.
    out.extend_from_slice(b".rsrc\0\0\0");
    put32(&mut out, 0);
    put32(&mut out, 0);
    put32(&mut out, data.len() as u32);
    put32(&mut out, data_at);
    put32(&mut out, relocations_at);
    put32(&mut out, 0);
    put16(&mut out, relocations.len() as u16);
    put16(&mut out, 0);
    put32(&mut out, 0x4030_0040);
    out.extend_from_slice(&data);
    // Each data entry holds an offset into the section; the linker adds the section's address.
    for &at in &relocations {
        put32(&mut out, at);
        put32(&mut out, 0);
        put16(&mut out, IMAGE_REL_AMD64_ADDR32NB);
    }
    // The static symbol of the section and its auxiliary record.
    out.extend_from_slice(b".rsrc\0\0\0");
    put32(&mut out, 0);
    put16(&mut out, 1);
    put16(&mut out, 0);
    out.extend_from_slice(&[3, 1]);
    put32(&mut out, data.len() as u32);
    put16(&mut out, relocations.len() as u16);
    out.resize(out.len() + 12, 0);
    // An empty string table: just its own size.
    put32(&mut out, 4);
    out
}
