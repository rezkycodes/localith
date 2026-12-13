//! glibc floor of a Linux PostgreSQL archive, read from its ELF files.
//!
//! Upstream publishes no glibc requirement, so the builder reads it from the
//! archive itself: every ELF file in the tree (server binaries and the shared
//! libraries bundled next to them) is scanned for `GLIBC_x.y` version needs of
//! `libc.so.6`, and the highest one is the floor. A bundled `libstdc++` is what
//! lifted the 2.36 builds above Ubuntu 22.04's glibc 2.35.
//!
//! Only ELF64 little-endian images are read (Linux x86_64 and aarch64).

use std::io::Read;

use flate2::read::GzDecoder;

use super::SourceError;

/// Section type of the `.gnu.version_r` table (version needs).
const SHT_GNU_VERNEED: u32 = 0x6fff_fffe;
/// The C library whose `GLIBC_x.y` versions we track.
const LIBC_SONAME: &[u8] = b"libc.so.6";
/// Magic at the start of every ELF file.
const ELF_MAGIC: &[u8] = b"\x7fELF";

/// Parses a version tag such as `GLIBC_2.36` into `(2, 36)`.
///
/// Returns `None` for anything that is not a numeric `GLIBC_` tag, such as
/// `GLIBC_PRIVATE`.
pub fn parse_glibc_version(name: &str) -> Option<(u32, u32)> {
    let rest = name.strip_prefix("GLIBC_")?;
    let (major, minor) = rest.split_once('.')?;
    let minor = minor.split('.').next()?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Highest `GLIBC_x.y` that one ELF image requires.
///
/// `Ok(None)` means the image is not a 64-bit little-endian ELF or needs no
/// glibc version. `Err` means the ELF headers are malformed, so the floor cannot
/// be known and the build must not guess.
pub fn elf_glibc_floor(image: &[u8]) -> Result<Option<(u32, u32)>, String> {
    if image.get(0..4) != Some(ELF_MAGIC) || image.get(4) != Some(&2) || image.get(5) != Some(&1) {
        return Ok(None);
    }
    let shoff = usize::try_from(read_u64(image, 0x28)?).map_err(|_| "bad e_shoff")?;
    let shentsize = usize::from(read_u16(image, 0x3a)?);
    let shnum = usize::from(read_u16(image, 0x3c)?);
    let mut best: Option<(u32, u32)> = None;
    for index in 0..shnum {
        let section = section_at(image, shoff, shentsize, index)?;
        if section.kind != SHT_GNU_VERNEED {
            continue;
        }
        let strtab = section_at(image, shoff, shentsize, section.link as usize)?;
        let strings = slice(image, strtab.offset, strtab.size)?;
        best = best.max(scan_verneed(image, strings, section.offset, section.info)?);
    }
    Ok(best)
}

/// Walks one `.gnu.version_r` table and returns the highest libc version.
fn scan_verneed(
    image: &[u8],
    strings: &[u8],
    start: usize,
    count: u32,
) -> Result<Option<(u32, u32)>, String> {
    let mut best: Option<(u32, u32)> = None;
    let mut need_at = start;
    for _ in 0..count {
        let aux_count = read_u16(image, advance(need_at, 2)?)?;
        let file = cstr(strings, read_u32(image, advance(need_at, 4)?)? as usize)?;
        let aux_next = read_u32(image, advance(need_at, 8)?)? as usize;
        let next = read_u32(image, advance(need_at, 12)?)? as usize;
        let mut aux_at = advance(need_at, aux_next)?;
        for _ in 0..aux_count {
            let name = cstr(strings, read_u32(image, advance(aux_at, 8)?)? as usize)?;
            if file == LIBC_SONAME
                && let Some(version) = std::str::from_utf8(name).ok().and_then(parse_glibc_version)
            {
                best = best.max(Some(version));
            }
            let aux_step = read_u32(image, advance(aux_at, 12)?)? as usize;
            if aux_step == 0 {
                break;
            }
            aux_at = advance(aux_at, aux_step)?;
        }
        if next == 0 {
            break;
        }
        need_at = advance(need_at, next)?;
    }
    Ok(best)
}

/// The fields of an ELF64 section header that the scanner needs.
struct Section {
    kind: u32,
    offset: usize,
    size: usize,
    link: u32,
    info: u32,
}

impl Section {
    fn read(image: &[u8], at: usize) -> Result<Self, String> {
        Ok(Self {
            kind: read_u32(image, advance(at, 4)?)?,
            offset: usize::try_from(read_u64(image, advance(at, 24)?)?)
                .map_err(|_| "bad sh_offset")?,
            size: usize::try_from(read_u64(image, advance(at, 32)?)?).map_err(|_| "bad sh_size")?,
            link: read_u32(image, advance(at, 40)?)?,
            info: read_u32(image, advance(at, 44)?)?,
        })
    }
}

/// `at + delta`, refusing overflow so a hostile offset cannot panic the builder.
fn advance(at: usize, delta: usize) -> Result<usize, String> {
    at.checked_add(delta)
        .ok_or_else(|| "ELF offset overflows".to_owned())
}

fn slice(image: &[u8], offset: usize, size: usize) -> Result<&[u8], String> {
    offset
        .checked_add(size)
        .and_then(|end| image.get(offset..end))
        .ok_or_else(|| "ELF table points outside the file".to_owned())
}

fn cstr(strings: &[u8], offset: usize) -> Result<&[u8], String> {
    let tail = strings
        .get(offset..)
        .ok_or_else(|| "ELF string offset outside the string table".to_owned())?;
    let end = tail
        .iter()
        .position(|byte| *byte == 0)
        .ok_or_else(|| "unterminated ELF string".to_owned())?;
    Ok(&tail[..end])
}

/// The `len` bytes at `at`, refusing offsets that overflow or leave the file.
fn bytes_at(image: &[u8], at: usize, len: usize) -> Result<&[u8], String> {
    at.checked_add(len)
        .and_then(|end| image.get(at..end))
        .ok_or_else(|| "truncated ELF header".to_owned())
}

fn read_u16(image: &[u8], at: usize) -> Result<u16, String> {
    let bytes = bytes_at(image, at, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(image: &[u8], at: usize) -> Result<u32, String> {
    let bytes = bytes_at(image, at, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(image: &[u8], at: usize) -> Result<u64, String> {
    let bytes = bytes_at(image, at, 8)?;
    let mut raw = [0u8; 8];
    raw.copy_from_slice(bytes);
    Ok(u64::from_le_bytes(raw))
}

/// The header of section `index`, whose table starts at `shoff`.
fn section_at(
    image: &[u8],
    shoff: usize,
    shentsize: usize,
    index: usize,
) -> Result<Section, String> {
    let at = index
        .checked_mul(shentsize)
        .and_then(|delta| shoff.checked_add(delta))
        .ok_or_else(|| "section table overflows".to_owned())?;
    Section::read(image, at)
}

/// Highest glibc version any ELF file in a `.tar.gz` archive requires.
///
/// Fails when an ELF file is malformed or when no file names a glibc version,
/// because every PostgreSQL build links the C library.
pub fn archive_glibc_floor(tar_gz: &[u8]) -> Result<(u32, u32), SourceError> {
    let mut archive = tar::Archive::new(GzDecoder::new(tar_gz));
    let entries = archive
        .entries()
        .map_err(|err| SourceError::new(format!("PostgreSQL archive is not a tar.gz: {err}")))?;
    let mut best: Option<(u32, u32)> = None;
    for entry in entries {
        let mut entry =
            entry.map_err(|err| SourceError::new(format!("PostgreSQL archive entry: {err}")))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let mut image = Vec::new();
        entry
            .read_to_end(&mut image)
            .map_err(|err| SourceError::new(format!("reading {path}: {err}")))?;
        let floor = elf_glibc_floor(&image)
            .map_err(|reason| SourceError::new(format!("{path}: {reason}")))?;
        best = best.max(floor);
    }
    best.ok_or_else(|| SourceError::new("PostgreSQL archive names no GLIBC version requirement"))
}

/// Test fixture: a minimal ELF64 little-endian image whose only glibc need is
/// `version` on `libc.so.6`. Layout: header, string table, `.gnu.version_r`,
/// then three section headers (null, string table, version needs).
#[cfg(test)]
pub(super) fn elf_needing(version: &str) -> Vec<u8> {
    fn align8(len: usize) -> usize {
        len.div_ceil(8) * 8
    }
    fn put(image: &mut [u8], at: usize, bytes: &[u8]) {
        image[at..at + bytes.len()].copy_from_slice(bytes);
    }
    let mut strtab = vec![0u8];
    let file_off = strtab.len() as u32;
    strtab.extend_from_slice(b"libc.so.6\0");
    let name_off = strtab.len() as u32;
    strtab.extend_from_slice(version.as_bytes());
    strtab.push(0);

    let mut image = vec![0u8; 64];
    image[..4].copy_from_slice(b"\x7fELF");
    image[4] = 2; // ELFCLASS64
    image[5] = 1; // ELFDATA2LSB
    image[6] = 1; // EV_CURRENT
    let strtab_at = image.len();
    image.extend_from_slice(&strtab);
    let verneed_at = align8(image.len());
    image.resize(verneed_at + 32, 0);
    // One Verneed entry for libc.so.6 with one Vernaux at +16.
    put(&mut image, verneed_at, &1u16.to_le_bytes());
    put(&mut image, verneed_at + 2, &1u16.to_le_bytes());
    put(&mut image, verneed_at + 4, &file_off.to_le_bytes());
    put(&mut image, verneed_at + 8, &16u32.to_le_bytes());
    let aux_at = verneed_at + 16;
    put(&mut image, aux_at + 6, &2u16.to_le_bytes());
    put(&mut image, aux_at + 8, &name_off.to_le_bytes());
    // Section headers: null, string table, version needs.
    let shoff = align8(image.len());
    image.resize(shoff + 3 * 64, 0);
    put(&mut image, 0x28, &(shoff as u64).to_le_bytes());
    put(&mut image, 0x3a, &64u16.to_le_bytes());
    put(&mut image, 0x3c, &3u16.to_le_bytes());
    let strtab_hdr = shoff + 64;
    put(&mut image, strtab_hdr + 4, &3u32.to_le_bytes());
    put(
        &mut image,
        strtab_hdr + 24,
        &(strtab_at as u64).to_le_bytes(),
    );
    put(
        &mut image,
        strtab_hdr + 32,
        &(strtab.len() as u64).to_le_bytes(),
    );
    let verneed_hdr = shoff + 128;
    put(&mut image, verneed_hdr + 4, &SHT_GNU_VERNEED.to_le_bytes());
    put(
        &mut image,
        verneed_hdr + 24,
        &(verneed_at as u64).to_le_bytes(),
    );
    put(&mut image, verneed_hdr + 32, &32u64.to_le_bytes());
    put(&mut image, verneed_hdr + 40, &1u32.to_le_bytes());
    put(&mut image, verneed_hdr + 44, &1u32.to_le_bytes());
    image
}

/// Test fixture: a `.tar.gz` holding the given `(path, bytes)` entries.
#[cfg(test)]
pub(super) fn tar_gz_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        for (path, body) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, path, *body)
                .expect("append");
        }
        builder.into_inner().expect("tar").finish().expect("gzip");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_elf_reports_the_glibc_it_names() {
        let image = elf_needing("GLIBC_2.34");
        assert_eq!(elf_glibc_floor(&image), Ok(Some((2, 34))));
    }

    #[test]
    fn only_libc_needs_count_toward_the_floor() {
        // A version tag of another library must not raise the floor.
        let mut image = elf_needing("GLIBC_2.34");
        let other = elf_needing("GLIBC_2.38");
        // Rename the fixture's libc.so.6 so the 2.38 need belongs to a different file.
        let file_at = image
            .windows(9)
            .position(|window| window == b"libc.so.6")
            .expect("fixture file name");
        image[file_at..file_at + 9].copy_from_slice(b"libz.so.1");
        assert_eq!(elf_glibc_floor(&image), Ok(None));
        assert_eq!(elf_glibc_floor(&other), Ok(Some((2, 38))));
    }

    #[test]
    fn parses_numeric_glibc_tags_only() {
        assert_eq!(parse_glibc_version("GLIBC_2.36"), Some((2, 36)));
        assert_eq!(parse_glibc_version("GLIBC_2.2.5"), Some((2, 2)));
        assert_eq!(parse_glibc_version("GLIBC_PRIVATE"), None);
        assert_eq!(parse_glibc_version("GCC_3.0"), None);
    }

    #[test]
    fn non_elf_bytes_have_no_floor() {
        assert_eq!(elf_glibc_floor(b"plain text"), Ok(None));
    }

    #[test]
    fn truncated_elf_header_is_an_error_not_a_guess() {
        let mut image = b"\x7fELF\x02\x01".to_vec();
        image.resize(20, 0);
        assert!(elf_glibc_floor(&image).is_err());
    }

    #[test]
    fn real_system_binary_reports_a_glibc_floor() {
        // Any dynamically linked Linux binary requires some GLIBC version. The
        // test skips hosts where /bin/sh is missing (it is not a fixture).
        let Ok(image) = std::fs::read("/bin/sh") else {
            return;
        };
        let floor = elf_glibc_floor(&image).expect("well-formed /bin/sh");
        assert!(floor.is_some_and(|(major, _)| major == 2), "{floor:?}");
    }

    #[test]
    fn archive_without_glibc_needs_is_rejected() {
        let mut tar_bytes = Vec::new();
        {
            let encoder =
                flate2::write::GzEncoder::new(&mut tar_bytes, flate2::Compression::fast());
            let mut builder = tar::Builder::new(encoder);
            let body = b"just text";
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "pg/readme.txt", &body[..])
                .expect("append");
            builder
                .into_inner()
                .expect("finish")
                .finish()
                .expect("gzip");
        }
        assert!(archive_glibc_floor(&tar_bytes).is_err());
    }
}
