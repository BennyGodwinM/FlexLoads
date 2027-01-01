//! The resources of the Windows programs, written by their build scripts: the file icon and the
//! version details that Explorer shows on the Details page of a program's properties.
//!
//! The logo is drawn in code, and this module packs it and the version details into an x86-64
//! COFF object with one `.rsrc` section, which the linker takes like any other object. No
//! resource compiler (`rc.exe`, `windres`) is involved.

use crate::logo;

/// The product name in every program's version details.
pub const PRODUCT: &str = "FlexLoads";
/// Icon sizes in pixels.
const SIZES: [usize; 4] = [16, 32, 48, 256];
const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
/// The Unicode code page, which the strings of the version details are written in.
const CODE_PAGE: u32 = 1200;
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

/// What one program says about itself in its version details.
pub struct FileInfo<'a> {
    /// What the program is, in a few words.
    pub description: &'a str,
    /// The name the file is shipped under.
    pub file_name: &'a str,
    /// Whether the program carries the logo as its file icon.
    pub icon: bool,
}

/// One resource: its type, its id within the type, and its contents.
struct Resource {
    kind: u32,
    id: u32,
    data: Vec<u8>,
}

/// The copyright line of the license, so the two cannot drift apart.
fn copyright() -> &'static str {
    include_str!("../../../LICENSE").lines().map(str::trim).find(|l| l.starts_with("Copyright")).unwrap_or("")
}

/// The version as the four numbers Windows stores. A suffix such as `-beta` is left out.
fn version_numbers(version: &str) -> [u32; 4] {
    let mut numbers = [0; 4];
    for (n, part) in numbers.iter_mut().zip(version.split('.')) {
        *n = part.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
    }
    numbers
}

/// A string as Windows stores it: UTF-16 with a closing zero.
fn wide(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for unit in s.encode_utf16().chain([0]) {
        put16(&mut out, unit);
    }
    out
}

/// One block of the version details: its length, the length and kind of its value, its name,
/// the value, and the blocks inside it. Every part starts on a 4-byte boundary. A text value is
/// measured in characters, any other in bytes.
fn block(name: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let pad = |out: &mut Vec<u8>| out.resize((out.len() + 3) & !3, 0);
    let mut out = Vec::new();
    put16(&mut out, 0);
    put16(&mut out, (if text { value.len() / 2 } else { value.len() }) as u16);
    put16(&mut out, u16::from(text));
    out.extend_from_slice(&wide(name));
    pad(&mut out);
    out.extend_from_slice(value);
    for child in children {
        pad(&mut out);
        out.extend_from_slice(child);
    }
    let length = (out.len() as u16).to_le_bytes();
    out[..2].copy_from_slice(&length);
    out
}

/// The version details (`VS_VERSIONINFO`) of one program, for `version` of the product.
fn version_info(info: &FileInfo, version: &str) -> Vec<u8> {
    let v = version_numbers(version);
    let (high, low) = (v[0] << 16 | v[1], v[2] << 16 | v[3]);
    // VS_FIXEDFILEINFO: signature, structure version, file version, product version, flags mask,
    // flags, operating system (32-bit Windows NT), file type (application), then three unused.
    let mut fixed = Vec::new();
    for field in [0xFEEF_04BD, 0x0001_0000, high, low, high, low, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] {
        put32(&mut fixed, field);
    }
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "FlexLoads project"),
        ("FileDescription", info.description),
        ("FileVersion", version),
        ("InternalName", info.file_name),
        ("LegalCopyright", copyright()),
        ("OriginalFilename", info.file_name),
        ("ProductName", PRODUCT),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|&(name, value)| block(name, &wide(value), true, &[]))
    .collect();
    // The strings are filed under their language and code page, which the translation repeats.
    let table = block(&format!("{:04X}{:04X}", LANGUAGE, CODE_PAGE), &[], true, &strings);
    let mut translation = Vec::new();
    put16(&mut translation, LANGUAGE as u16);
    put16(&mut translation, CODE_PAGE as u16);
    let children = [block("StringFileInfo", &[], true, &[table]), block("VarFileInfo", &[], true, &[block("Translation", &translation, false, &[])])];
    block("VS_VERSION_INFO", &fixed, false, &children)
}

/// Contents of the `.rsrc` section, and the offsets of the fields that need relocating.
/// `resources` are in ascending order of type, then id.
fn section(resources: &[Resource]) -> (Vec<u8>, Vec<u32>) {
    // Layout: root, one directory per type, one language directory per resource, one data
    // entry per resource, then the data. A directory takes 16 bytes plus 8 per entry.
    let mut kinds: Vec<u32> = resources.iter().map(|r| r.kind).collect();
    kinds.dedup();
    let count = resources.len() as u32;
    let types = 16 + kinds.len() as u32 * 8;
    let languages = types + kinds.len() as u32 * 16 + count * 8;
    let data_entries = languages + count * 24;

    let mut out = Vec::new();
    let mut at = types;
    let mut root = Vec::new();
    for &kind in &kinds {
        root.push((kind, SUBDIRECTORY | at));
        at += 16 + resources.iter().filter(|r| r.kind == kind).count() as u32 * 8;
    }
    directory(&mut out, &root);
    for &kind in &kinds {
        let ids: Vec<(u32, u32)> = resources.iter().enumerate().filter(|(_, r)| r.kind == kind).map(|(i, r)| (r.id, SUBDIRECTORY | (languages + i as u32 * 24))).collect();
        directory(&mut out, &ids);
    }
    for i in 0..count {
        directory(&mut out, &[(LANGUAGE, data_entries + i * 16)]);
    }

    let align = |v: u32| (v + 7) & !7;
    let mut at = align(data_entries + count * 16);
    let mut relocations = Vec::new();
    for r in resources {
        relocations.push(out.len() as u32);
        put32(&mut out, at);
        put32(&mut out, r.data.len() as u32);
        put32(&mut out, 0);
        put32(&mut out, 0);
        at = align(at + r.data.len() as u32);
    }
    for r in resources {
        out.resize(align(out.len() as u32) as usize, 0);
        out.extend_from_slice(&r.data);
    }
    out.resize(align(out.len() as u32) as usize, 0);
    (out, relocations)
}

/// An x86-64 COFF object that holds a program's resources: its version details and, if asked
/// for, the logo as its icon (group id 1).
pub fn object(info: &FileInfo) -> Vec<u8> {
    let mut resources = Vec::new();
    if info.icon {
        let images: Vec<Vec<u8>> = SIZES.iter().map(|&n| image(n)).collect();
        let group = group(&images);
        resources.extend(images.into_iter().enumerate().map(|(i, data)| Resource { kind: RT_ICON, id: i as u32 + 1, data }));
        resources.push(Resource { kind: RT_GROUP_ICON, id: 1, data: group });
    }
    resources.push(Resource { kind: RT_VERSION, id: 1, data: version_info(info, crate::VERSION) });
    let (data, relocations) = section(&resources);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn word(data: &[u8], at: usize) -> usize {
        u16::from_le_bytes([data[at], data[at + 1]]) as usize
    }

    fn long(data: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
    }

    /// Reads a block back: its name, its value, and the bytes of the blocks inside it.
    fn read(data: &[u8]) -> (String, &[u8], &[u8]) {
        let (length, value, text) = (word(data, 0), word(data, 2), word(data, 4) == 1);
        let mut at = 6;
        let mut name = Vec::new();
        while word(data, at) != 0 {
            name.push(word(data, at) as u16);
            at += 2;
        }
        let start = (at + 2 + 3) & !3;
        let end = (start + if text { value * 2 } else { value }).min(length);
        (String::from_utf16(&name).unwrap(), &data[start..end], &data[((end + 3) & !3).min(length)..length])
    }

    /// The blocks that follow one another in `data`.
    fn each(mut data: &[u8]) -> Vec<&[u8]> {
        let mut out = Vec::new();
        while data.len() >= 6 {
            let length = word(data, 0);
            out.push(&data[..length]);
            data = &data[((length + 3) & !3).min(data.len())..];
        }
        out
    }

    #[test]
    fn version_numbers_ignore_a_suffix() {
        assert_eq!(version_numbers("1.0.2"), [1, 0, 2, 0]);
        assert_eq!(version_numbers("2.11.0-beta"), [2, 11, 0, 0]);
        assert_eq!(version_numbers("3"), [3, 0, 0, 0]);
    }

    #[test]
    fn version_details_read_back() {
        let data = version_info(&FileInfo { description: "A test program", file_name: "test.exe", icon: false }, "1.2.3");
        assert_eq!(word(&data, 0), data.len());
        let (name, fixed, children) = read(&data);
        assert_eq!(name, "VS_VERSION_INFO");
        assert_eq!(fixed.len(), 52);
        assert_eq!(long(fixed, 0), 0xFEEF_04BD);
        // File and product version: 1.2 in the high half, 3.0 in the low half.
        assert_eq!([long(fixed, 8), long(fixed, 12), long(fixed, 16), long(fixed, 20)], [0x0001_0002, 0x0003_0000, 0x0001_0002, 0x0003_0000]);

        let children = each(children);
        assert_eq!(children.len(), 2);
        let (name, _, tables) = read(children[0]);
        assert_eq!(name, "StringFileInfo");
        let (name, _, strings) = read(each(tables)[0]);
        assert_eq!(name, "040904B0");
        let strings: Vec<(String, String)> = each(strings)
            .into_iter()
            .map(|s| {
                let (name, value, _) = read(s);
                let units: Vec<u16> = value.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                (name, String::from_utf16(&units).unwrap().trim_end_matches('\0').to_string())
            })
            .collect();
        let get = |key: &str| strings.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
        assert_eq!(get("ProductName"), Some("FlexLoads"));
        assert_eq!(get("ProductVersion"), Some("1.2.3"));
        assert_eq!(get("FileVersion"), Some("1.2.3"));
        assert_eq!(get("FileDescription"), Some("A test program"));
        assert_eq!(get("OriginalFilename"), Some("test.exe"));
        assert!(get("LegalCopyright").is_some_and(|c| c.starts_with("Copyright")));

        let (name, _, vars) = read(children[1]);
        assert_eq!(name, "VarFileInfo");
        let (name, translation, _) = read(each(vars)[0]);
        assert_eq!(name, "Translation");
        assert_eq!(translation, [0x09, 0x04, 0xB0, 0x04]);
    }

    #[test]
    fn section_lists_every_resource() {
        let resources = [
            Resource { kind: RT_ICON, id: 1, data: vec![1; 5] },
            Resource { kind: RT_ICON, id: 2, data: vec![2; 9] },
            Resource { kind: RT_GROUP_ICON, id: 1, data: vec![3; 3] },
            Resource { kind: RT_VERSION, id: 1, data: vec![4; 8] },
        ];
        let (data, relocations) = section(&resources);
        // Root: three types, in ascending order, each pointing at a directory.
        assert_eq!(word(&data, 14), 3);
        let kinds: Vec<u32> = (0..3).map(|i| long(&data, 16 + i * 8)).collect();
        assert_eq!(kinds, [RT_ICON, RT_GROUP_ICON, RT_VERSION]);
        // Follow type > id > language down to the data of every resource.
        let mut found = Vec::new();
        for t in 0..3 {
            let ids = (long(&data, 20 + t * 8) & !SUBDIRECTORY) as usize;
            for i in 0..word(&data, ids + 14) {
                let language = (long(&data, ids + 16 + i * 8 + 4) & !SUBDIRECTORY) as usize;
                assert_eq!(long(&data, language + 16), LANGUAGE);
                let entry = long(&data, language + 20) as usize;
                assert!(relocations.contains(&(entry as u32)));
                let (at, size) = (long(&data, entry) as usize, long(&data, entry + 4) as usize);
                found.push(data[at..at + size].to_vec());
            }
        }
        let expected: Vec<Vec<u8>> = resources.iter().map(|r| r.data.clone()).collect();
        assert_eq!(found, expected);
    }
}
