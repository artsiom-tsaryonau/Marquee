//! Bounded read-only identity inspection of XDVDFS discs (their XEX2 program) and
//! Xbox Live Arcade packages. No decryption or execution.
//! Layout checked against Xenia Canary 451f915's disc_image_device.cc / xex2_info.h.
use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const SECTOR: u64 = 2048;
const MAGIC: &[u8] = b"MICROSOFT*XBOX*MEDIA";
const OFFSETS: [u64; 5] = [0, 0xfb20, 0x20600, 0x2080000, 0xfd90000];
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Disc {
    pub title_id: String,
    pub media_id: String,
    pub version: u32,
    pub disc_number: u8,
    pub disc_count: u8,
    pub partition_offset: u64,
    pub boot_bytes: u64,
    /// The name an Arcade package gives itself. A disc has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Bytes of a package header that hold everything read here.
const PACKAGE_HEADER: usize = 0x1800;
const ARCADE: u32 = 0x000D_0000;

fn is_package_magic(magic: &[u8]) -> bool {
    matches!(magic, b"LIVE" | b"PIRS" | b"CON ")
}

/// A UTF-16BE name field of `bytes` bytes, without control characters.
fn utf16_name(header: &[u8], at: usize, bytes: usize) -> Option<String> {
    let units: Vec<u16> = header[at..at + bytes]
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .take_while(|u| *u != 0)
        .collect();
    let name: String = String::from_utf16(&units)
        .ok()?
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let name = name.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// Identity of an Arcade package that is one file (an STFS volume).
fn package_identity(header: &[u8]) -> Result<Disc> {
    if header.len() < PACKAGE_HEADER || !is_package_magic(&header[..4]) {
        return Err(invalid("Not an Xbox 360 package"));
    }
    if be32(header, 0x344) != ARCADE {
        return Err(invalid(
            "Only Xbox 360 Arcade packages are supported, not saves, add-ons or updates",
        ));
    }
    if be32(header, 0x3a9) != 0 {
        return Err(invalid(
            "This package keeps its game in separate data files, which is not supported",
        ));
    }
    let title_id = be32(header, 0x360);
    if matches!(title_id, 0 | u32::MAX) {
        return Err(invalid("Invalid Xbox 360 title ID"));
    }
    Ok(Disc {
        title_id: format!("{title_id:08X}"),
        media_id: format!("{:08X}", be32(header, 0x354)),
        version: be32(header, 0x358),
        disc_number: 1,
        disc_count: 1,
        partition_offset: 0,
        boot_bytes: 0,
        // The English display name, else the title name.
        name: utf16_name(header, 0x411, 128).or_else(|| utf16_name(header, 0x1691, 128)),
    })
}

/// An Arcade package stored on a game disc, as a byte range of the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscPackage {
    pub offset: u64,
    pub size: u64,
    pub identity: Disc,
}

/// One directory entry: name, whether it is a folder, and its byte range.
struct Item {
    name: String,
    folder: bool,
    at: u64,
    size: u64,
}

fn directory(
    file: &mut File,
    partition: u64,
    at: u64,
    size: u64,
    length: u64,
) -> Result<Vec<Item>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    if size > 32 * 1024 * 1024 {
        return Err(invalid("Invalid XDVDFS directory size"));
    }
    let data = read(file, at, size as usize, length)?;
    let (mut pending, mut seen, mut items) = (vec![0usize], BTreeSet::new(), Vec::new());
    while let Some(offset) = pending.pop() {
        if seen.len() >= 65_536 || !seen.insert(offset) {
            return Err(invalid("Cyclic or excessive XDVDFS directory links"));
        }
        range(offset as u64, 14, data.len() as u64)?;
        let name_size = data[offset + 13] as usize;
        range(offset as u64 + 14, name_size as u64, data.len() as u64)?;
        let entry = &data[offset..offset + 14 + name_size];
        for child in [0, 2] {
            let ordinal = u16::from_le_bytes(entry[child..child + 2].try_into().unwrap());
            if ordinal != 0 && ordinal != u16::MAX {
                pending.push(usize::from(ordinal) * 4);
            }
        }
        let name = String::from_utf8_lossy(&entry[14..]).into_owned();
        let at = partition + u64::from(le32(entry, 4)) * SECTOR;
        let size = u64::from(le32(entry, 8));
        range(at, size, length)?;
        items.push(Item {
            name,
            folder: entry[12] & 0x10 != 0,
            at,
            size,
        });
    }
    Ok(items)
}

/// The Arcade packages a disc carries under
/// `Content/<profile>/<title ID>/000D0000/`.
pub fn arcade_on_disc(path: &Path) -> Result<Vec<DiscPackage>> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    for partition in OFFSETS {
        let at = partition + 32 * SECTOR;
        if range(at, SECTOR, length).is_err() {
            continue;
        }
        let header = read(&mut file, at, SECTOR as usize, length)?;
        if &header[..20] != MAGIC {
            continue;
        }
        let root_at = partition + u64::from(le32(&header, 20)) * SECTOR;
        let root_size = u64::from(le32(&header, 24));
        // Walk the four fixed folder levels, keeping only what matches.
        let mut folders = vec![(root_at, root_size)];
        for level in 0..4 {
            let mut next = Vec::new();
            for (at, size) in folders {
                for item in directory(&mut file, partition, at, size, length)? {
                    let wanted = match level {
                        0 => item.name.eq_ignore_ascii_case("Content"),
                        3 => item.name.eq_ignore_ascii_case("000D0000"),
                        _ => true,
                    };
                    if item.folder && wanted {
                        next.push((item.at, item.size));
                    }
                }
            }
            folders = next;
        }
        let mut found = Vec::new();
        for (at, size) in folders {
            for item in directory(&mut file, partition, at, size, length)? {
                if item.folder || item.size < PACKAGE_HEADER as u64 {
                    continue;
                }
                let header = read(&mut file, item.at, PACKAGE_HEADER, length)?;
                if let Ok(identity) = package_identity(&header) {
                    found.push(DiscPackage {
                        offset: item.at,
                        size: item.size,
                        identity,
                    });
                }
            }
        }
        found.sort_by_key(|p| p.offset);
        return Ok(found);
    }
    Err(invalid("No supported XDVDFS game partition found"))
}
fn invalid(message: &str) -> AppError {
    AppError::new("XBOX360_FORMAT", message)
}
fn range(at: u64, bytes: u64, length: u64) -> Result<()> {
    if at.checked_add(bytes).is_none_or(|end| end > length) {
        return Err(invalid(
            "Disc metadata or executable range exceeds the file",
        ));
    }
    Ok(())
}
fn read(file: &mut File, at: u64, bytes: usize, length: u64) -> Result<Vec<u8>> {
    range(at, bytes as u64, length)?;
    file.seek(SeekFrom::Start(at))?;
    let mut b = vec![0; bytes];
    file.read_exact(&mut b)?;
    Ok(b)
}
fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}
/// Detect the shared original-Xbox / Xbox 360 volume marker without guessing
/// which console it belongs to. Keeps legacy ISO intake out of PlayStation paths.
pub fn has_partition(path: &Path) -> Result<bool> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    for partition in OFFSETS {
        let at = partition + 32 * SECTOR;
        if range(at, 20, length).is_ok() && read(&mut file, at, 20, length)? == MAGIC {
            return Ok(true);
        }
    }
    Ok(false)
}
pub fn inspect(path: &Path) -> Result<Disc> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(invalid("Choose a regular Xbox 360 ISO"));
    }
    let length = meta.len();
    let mut file = File::open(path)?;
    if length >= PACKAGE_HEADER as u64 && is_package_magic(&read(&mut file, 0, 4, length)?) {
        return package_identity(&read(&mut file, 0, PACKAGE_HEADER, length)?);
    }
    for partition in OFFSETS {
        let at = partition + 32 * SECTOR;
        if range(at, SECTOR, length).is_err() {
            continue;
        }
        let header = read(&mut file, at, SECTOR as usize, length)?;
        if &header[..20] != MAGIC {
            continue;
        }
        if &header[0x7ec..] != MAGIC {
            return Err(invalid("Incomplete XDVDFS volume descriptor"));
        }
        let root_at = partition + u64::from(le32(&header, 20)) * SECTOR;
        let root_size = le32(&header, 24) as usize;
        if !(14..=32 * 1024 * 1024).contains(&root_size) {
            return Err(invalid("Invalid XDVDFS root directory size"));
        }
        let root = read(&mut file, root_at, root_size, length)?;
        let mut pending = vec![0usize];
        let mut seen = BTreeSet::new();
        let mut boot = None;
        while let Some(offset) = pending.pop() {
            if seen.len() >= 65_536 || !seen.insert(offset) {
                return Err(invalid("Cyclic or excessive XDVDFS directory links"));
            }
            range(offset as u64, 14, root.len() as u64)?;
            let name_size = root[offset + 13] as usize;
            range(offset as u64 + 14, name_size as u64, root.len() as u64)?;
            if name_size == 0 {
                return Err(invalid("Empty XDVDFS directory entry"));
            }
            let entry = &root[offset..offset + 14 + name_size];
            for child in [0, 2] {
                let ordinal = u16::from_le_bytes(entry[child..child + 2].try_into().unwrap());
                if ordinal != 0 {
                    pending.push(usize::from(ordinal) * 4);
                }
            }
            let name = &entry[14..];
            if name.iter().any(|b| matches!(b, 0 | b'/' | b'\\')) {
                return Err(invalid("Invalid XDVDFS entry name"));
            }
            let data_at = partition + u64::from(le32(entry, 4)) * SECTOR;
            let size = u64::from(le32(entry, 8));
            range(data_at, size, length)?;
            if name.eq_ignore_ascii_case(b"default.xex")
                && (entry[12] & 0x10 != 0 || boot.replace((data_at, size)).is_some())
            {
                return Err(invalid("Ambiguous or invalid default.xex"));
            }
        }
        let (boot_at, boot_bytes) = boot.ok_or_else(|| invalid("No Xbox 360 default.xex in the disc root; original Xbox XBE discs are not supported by Xenia"))?;
        let header = read(&mut file, boot_at, 24, length)?;
        if boot_bytes < 24 || &header[..4] != b"XEX2" {
            return Err(invalid("Disc boot file is not an XEX2 executable"));
        }
        let count = u64::from(be32(&header, 20));
        let pe_at = u64::from(be32(&header, 8));
        let table_size = count * 8;
        if count == 0 || count > 4096 || pe_at > boot_bytes {
            return Err(invalid("Invalid XEX2 optional header bounds"));
        }
        range(24, table_size, pe_at)?;
        let table = read(&mut file, boot_at + 24, table_size as usize, length)?;
        let mut execution = None;
        for item in table.chunks_exact(8) {
            if be32(item, 0) == 0x0004_0006 {
                let at = u64::from(be32(item, 4));
                if execution.replace(at).is_some() || at < 24 + table_size {
                    return Err(invalid("Ambiguous XEX2 execution information"));
                }
                range(at, 24, pe_at)?;
            }
        }
        let at = execution.ok_or_else(|| invalid("XEX2 execution information is missing"))?;
        let info = read(&mut file, boot_at + at, 24, length)?;
        let title_id = be32(&info, 12);
        if matches!(title_id, 0 | u32::MAX) {
            return Err(invalid("Invalid Xbox 360 title ID"));
        }
        return Ok(Disc {
            title_id: format!("{title_id:08X}"),
            media_id: format!("{:08X}", be32(&info, 0)),
            version: be32(&info, 4),
            disc_number: info[18],
            disc_count: info[19],
            partition_offset: partition,
            boot_bytes,
            name: None,
        });
    }
    Err(invalid("No supported XDVDFS game partition found"))
}

/// Synthetic metadata only; contains no executable program or retail game bytes.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn test_disc() -> Vec<u8> {
    let mut b = vec![0; 100 * 2048];
    let volume = 32 * 2048;
    b[volume..volume + 20].copy_from_slice(MAGIC);
    b[volume + 0x7ec..volume + 2048].copy_from_slice(MAGIC);
    b[volume + 20..volume + 24].copy_from_slice(&40u32.to_le_bytes());
    b[volume + 24..volume + 28].copy_from_slice(&128u32.to_le_bytes());
    let root = 40 * 2048;
    b[root + 4..root + 8].copy_from_slice(&48u32.to_le_bytes());
    b[root + 8..root + 12].copy_from_slice(&512u32.to_le_bytes());
    b[root + 13] = 11;
    b[root + 14..root + 25].copy_from_slice(b"default.xex");
    let boot = 48 * 2048;
    b[boot..boot + 4].copy_from_slice(b"XEX2");
    b[boot + 8..boot + 12].copy_from_slice(&256u32.to_be_bytes());
    b[boot + 20..boot + 24].copy_from_slice(&1u32.to_be_bytes());
    b[boot + 24..boot + 28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
    b[boot + 28..boot + 32].copy_from_slice(&64u32.to_be_bytes());
    b[boot + 64..boot + 68].copy_from_slice(&0x12345678u32.to_be_bytes());
    b[boot + 68..boot + 72].copy_from_slice(&1u32.to_be_bytes());
    b[boot + 76..boot + 80].copy_from_slice(&0x53450841u32.to_be_bytes());
    b[boot + 82] = 1;
    b[boot + 83] = 1;
    b
}

/// A synthetic Arcade package header with no game contents.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn test_package(name: &str, title_id: u32) -> Vec<u8> {
    let mut b = vec![0; 0x2000];
    b[..4].copy_from_slice(b"PIRS");
    b[0x344..0x348].copy_from_slice(&ARCADE.to_be_bytes());
    b[0x360..0x364].copy_from_slice(&title_id.to_be_bytes());
    for (i, unit) in name.encode_utf16().enumerate() {
        b[0x411 + i * 2..0x413 + i * 2].copy_from_slice(&unit.to_be_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn reads_plain_and_partitioned_discs_without_game_execution() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("untrusted name.iso");
        let b = test_disc();
        for partition in [0, 0xfd90000] {
            let mut file = File::create(&path).unwrap();
            file.set_len(partition + b.len() as u64).unwrap();
            file.seek(SeekFrom::Start(partition)).unwrap();
            file.write_all(&b).unwrap();
            let d = inspect(&path).unwrap();
            assert_eq!(d.title_id, "53450841");
            assert_eq!(d.media_id, "12345678");
            assert_eq!(d.partition_offset, partition);
            assert_eq!(d.disc_number, 1);
            assert!(has_partition(&path).unwrap());
            assert!(
                crate::iso::identify_disc_iso(&path).is_err(),
                "must not be classified as PlayStation"
            );
        }
        if marquee_platform::plant_link(&path, temp.path().join("link.iso")) {
            assert!(inspect(&temp.path().join("link.iso")).is_err());
        }
    }
    /// Add one directory entry at `at`, linking a `right` sibling if given.
    fn entry(
        b: &mut [u8],
        at: usize,
        right: usize,
        sector: u32,
        size: u32,
        folder: bool,
        name: &str,
    ) {
        b[at + 2..at + 4].copy_from_slice(&((right / 4) as u16).to_le_bytes());
        b[at + 4..at + 8].copy_from_slice(&sector.to_le_bytes());
        b[at + 8..at + 12].copy_from_slice(&size.to_le_bytes());
        b[at + 12] = if folder { 0x10 } else { 0 };
        b[at + 13] = name.len() as u8;
        b[at + 14..at + 14 + name.len()].copy_from_slice(name.as_bytes());
    }

    #[test]
    fn arcade_packages_are_identified_alone_and_found_on_a_disc() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("game.xbla");
        let package = test_package("Taxi Game", 0x58410A34);
        fs::write(&path, &package).unwrap();
        let found = inspect(&path).unwrap();
        assert_eq!(found.title_id, "58410A34");
        assert_eq!(found.name.as_deref(), Some("Taxi Game"));
        for (at, value) in [(0x344usize, 2u32), (0x3a9, 1), (0x360, 0)] {
            let mut bad = package.clone();
            bad[at..at + 4].copy_from_slice(&value.to_be_bytes());
            fs::write(&path, bad).unwrap();
            assert!(inspect(&path).is_err(), "bad field at {at:#x}");
        }

        // root/Content/<profile>/<title>/000D0000/<package>, plus a decoy.
        let mut disc = test_disc();
        let sector = |n: usize| n * 2048;
        entry(&mut disc, sector(40) + 64, 0, 60, 64, true, "Content");
        disc[sector(40) + 2..sector(40) + 4].copy_from_slice(&16u16.to_le_bytes());
        entry(&mut disc, sector(60), 0, 61, 64, true, "0000000000000000");
        entry(&mut disc, sector(61), 0, 62, 64, true, "58410A34");
        entry(&mut disc, sector(62), 0, 63, 128, true, "000D0000");
        entry(&mut disc, sector(63), 64, 70, 0x2000, false, "AAAA");
        entry(
            &mut disc,
            sector(63) + 64,
            0,
            80,
            0x2000,
            false,
            "NOTAPACKAGE",
        );
        disc[sector(70)..sector(70) + 0x2000].copy_from_slice(&package);
        let iso = temp.path().join("disc.iso");
        fs::write(&iso, disc).unwrap();
        let packages = arcade_on_disc(&iso).unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].offset, sector(70) as u64);
        assert_eq!(packages[0].identity.name.as_deref(), Some("Taxi Game"));
        assert!(inspect(&iso).unwrap().name.is_none());
    }

    #[test]
    fn rejects_wrong_console_and_damaged_directory_or_executable_bounds() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Vanquish.iso");
        let root = 40 * 2048;
        let boot = 48 * 2048;
        for (at, bytes) in [
            (32 * 2048, b"NOT A DISC".to_vec()),
            (32 * 2048 + 0x7ec, vec![0; 20]),
            (32 * 2048 + 20, u32::MAX.to_le_bytes().to_vec()),
            (root + 2, 40u16.to_le_bytes().to_vec()), // link to malformed node
            (root + 4, u32::MAX.to_le_bytes().to_vec()),
            (root + 13, vec![255]),
            (root + 14, b"default.xbe".to_vec()),
            (boot, b"XBEH".to_vec()),
            (boot + 20, 4097u32.to_be_bytes().to_vec()),
            (boot + 28, 255u32.to_be_bytes().to_vec()),
            (boot + 76, 0u32.to_be_bytes().to_vec()),
        ] {
            let mut b = test_disc();
            b[at..at + bytes.len()].copy_from_slice(&bytes);
            fs::write(&path, b).unwrap();
            assert!(inspect(&path).is_err(), "bad field at {at}");
        }
        fs::write(&path, b"XEX2").unwrap();
        assert!(inspect(&path).is_err());
    }
    #[test]
    fn directory_cycles_and_duplicate_execution_headers_are_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("game.iso");
        let mut b = test_disc();
        let root = 40 * 2048;
        b[root + 2..root + 4].copy_from_slice(&16u16.to_le_bytes());
        let node = b[root..root + 25].to_vec();
        b[root + 64..root + 89].copy_from_slice(&node);
        fs::write(&path, b).unwrap();
        assert!(inspect(&path).is_err());
        let mut b = test_disc();
        let boot = 48 * 2048;
        b[boot + 20..boot + 24].copy_from_slice(&2u32.to_be_bytes());
        let header = b[boot + 24..boot + 32].to_vec();
        b[boot + 32..boot + 40].copy_from_slice(&header);
        fs::write(&path, b).unwrap();
        assert!(inspect(&path).is_err());
    }
}
