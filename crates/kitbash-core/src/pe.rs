// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Just enough PE reading for the proxy picker: which DLLs an exe imports
//! (normal and delay-loaded), and a DLL's version-resource strings.

use anyhow::{ensure, Context, Result};
use std::collections::BTreeSet;
use std::path::Path;

fn u16le(d: &[u8], o: usize) -> Option<usize> {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
}
fn u32le(d: &[u8], o: usize) -> Option<usize> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

struct Pe<'a> {
    d: &'a [u8],
    /// (virtual address, virtual size, raw offset, raw size)
    sections: Vec<(usize, usize, usize, usize)>,
    dirs: usize,
    ndirs: usize,
}

impl<'a> Pe<'a> {
    fn new(d: &'a [u8]) -> Result<Self> {
        ensure!(d.starts_with(b"MZ"), "not a PE file");
        let pe = u32le(d, 0x3c).context("truncated")?;
        ensure!(d.get(pe..pe + 4) == Some(b"PE\0\0"), "not a PE file");
        let nsec = u16le(d, pe + 6).context("truncated")?;
        let opt = pe + 24;
        let opt_size = u16le(d, pe + 20).context("truncated")?;
        let (dirs, ndirs) = match u16le(d, opt).context("truncated")? {
            0x10b => (opt + 96, u32le(d, opt + 92).unwrap_or(0)),
            0x20b => (opt + 112, u32le(d, opt + 108).unwrap_or(0)),
            m => anyhow::bail!("unknown PE optional header magic {m:#x}"),
        };
        let mut sections = Vec::new();
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            sections.push((
                u32le(d, s + 12).context("truncated")?,
                u32le(d, s + 8).context("truncated")?,
                u32le(d, s + 20).context("truncated")?,
                u32le(d, s + 16).context("truncated")?,
            ));
        }
        Ok(Pe { d, sections, dirs, ndirs: ndirs.min(16) })
    }

    fn off(&self, rva: usize) -> Option<usize> {
        self.sections
            .iter()
            .find(|(va, vs, _, rs)| rva >= *va && rva < va + (*vs).max(*rs))
            .map(|(va, _, ro, _)| rva - va + ro)
            .filter(|o| *o < self.d.len())
    }

    fn dir(&self, i: usize) -> Option<(usize, usize)> {
        if i >= self.ndirs {
            return None;
        }
        let rva = u32le(self.d, self.dirs + i * 8)?;
        let size = u32le(self.d, self.dirs + i * 8 + 4)?;
        (rva != 0).then_some((rva, size))
    }

    fn cstr(&self, rva: usize) -> Option<String> {
        let o = self.off(rva)?;
        let end = self.d[o..].iter().take(260).position(|b| *b == 0)?;
        Some(String::from_utf8_lossy(&self.d[o..o + end]).to_lowercase())
    }

    /// Names from a descriptor table: `stride` bytes per entry, name RVA at `name_at`.
    fn names(&self, dir: usize, stride: usize, name_at: usize) -> Vec<String> {
        let Some((rva, _)) = self.dir(dir) else { return Vec::new() };
        let Some(mut o) = self.off(rva) else { return Vec::new() };
        let mut out = Vec::new();
        for _ in 0..4096 {
            let Some(name) = u32le(self.d, o + name_at) else { break };
            if name == 0 {
                break;
            }
            if let Some(n) = self.cstr(name) {
                out.push(n);
            }
            o += stride;
        }
        out
    }
}

/// The DLL's own name as recorded in its export directory (lower-case).
pub fn export_name(d: &[u8]) -> Option<String> {
    let pe = Pe::new(d).ok()?;
    let (rva, _) = pe.dir(0)?;
    let o = pe.off(rva)?;
    pe.cstr(u32le(d, o + 12)?)
}

/// Lower-case DLL names the exe imports, delay-loaded ones included.
pub fn imports_bytes(d: &[u8]) -> Result<BTreeSet<String>> {
    let pe = Pe::new(d)?;
    let mut s: BTreeSet<String> = pe.names(1, 20, 12).into_iter().collect();
    s.extend(pe.names(13, 32, 4));
    Ok(s)
}

pub fn imports(path: &Path) -> Result<BTreeSet<String>> {
    imports_bytes(&std::fs::read(path).with_context(|| format!("read {}", path.display()))?)
}

/// A version-resource string (`OriginalFilename`, `ProductName` …) by scanning
/// for its UTF-16 key; good enough to tell whose DLL sits in a slot.
pub fn version_string(d: &[u8], key: &str) -> Option<String> {
    let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    // search inside the version resource: the same key can also be a string the program itself uses
    // (OpenRR 0.2.0's plugin reads games' "ProductName" and has that string in its data before the resource)
    let vi = utf16("VS_VERSION_INFO");
    let start = d.windows(vi.len()).rposition(|w| w == vi).unwrap_or(0);
    let mut needle = utf16(key);
    needle.extend([0, 0]);
    let at = start + d[start..].windows(needle.len()).position(|w| w == needle)?;
    // the value starts at the next 32-bit boundary
    let mut o = at + needle.len();
    o = (o + 3) & !3;
    let mut units = Vec::new();
    while let Some(u) = u16le(d, o) {
        if u == 0 || units.len() > 256 {
            break;
        }
        units.push(u as u16);
        o += 2;
    }
    let s = String::from_utf16_lossy(&units).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A minimal PE32+ with one section holding an import and a delay-import table.
    pub fn tiny_exe(imports: &[&str], delay: &[&str]) -> Vec<u8> {
        let mut d = vec![0u8; 0x400];
        d[0..2].copy_from_slice(b"MZ");
        d[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        d[0x80..0x84].copy_from_slice(b"PE\0\0");
        d[0x86..0x88].copy_from_slice(&1u16.to_le_bytes()); // sections
        d[0x94..0x96].copy_from_slice(&240u16.to_le_bytes()); // optional header size
        let opt = 0x98;
        d[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        d[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        // section: va 0x1000, raw at 0x200, 0x200 bytes
        let s = opt + 240;
        d[s + 8..s + 12].copy_from_slice(&0x200u32.to_le_bytes());
        d[s + 12..s + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        d[s + 16..s + 20].copy_from_slice(&0x200u32.to_le_bytes());
        d[s + 20..s + 24].copy_from_slice(&0x200u32.to_le_bytes());
        let put_dir = |d: &mut Vec<u8>, i: usize, rva: u32| d[opt + 112 + i * 8..opt + 116 + i * 8].copy_from_slice(&rva.to_le_bytes());
        // names at raw 0x300 (= rva 0x1100)
        let mut name_rva = Vec::new();
        let mut at = 0x300;
        for n in imports.iter().chain(delay) {
            name_rva.push(0x1000 + (at - 0x200) as u32);
            d[at..at + n.len()].copy_from_slice(n.as_bytes());
            at += n.len() + 1;
        }
        // import descriptors at raw 0x200 (rva 0x1000), delay at raw 0x280 (rva 0x1080)
        put_dir(&mut d, 1, 0x1000);
        for (i, r) in name_rva.iter().take(imports.len()).enumerate() {
            let o = 0x200 + i * 20;
            d[o + 12..o + 16].copy_from_slice(&r.to_le_bytes());
        }
        if !delay.is_empty() {
            put_dir(&mut d, 13, 0x1080);
            for (i, r) in name_rva.iter().skip(imports.len()).enumerate() {
                let o = 0x280 + i * 32;
                d[o..o + 4].copy_from_slice(&1u32.to_le_bytes());
                d[o + 4..o + 8].copy_from_slice(&r.to_le_bytes());
            }
        }
        d
    }

    #[test]
    fn reads_imports_and_delay_imports() {
        let d = tiny_exe(&["KERNEL32.dll", "dxgi.dll"], &["VERSION.dll"]);
        let s = imports_bytes(&d).unwrap();
        assert_eq!(s.into_iter().collect::<Vec<_>>(), ["dxgi.dll", "kernel32.dll", "version.dll"]);
        assert!(imports_bytes(b"not a pe").is_err());
    }

    #[test]
    fn finds_version_strings() {
        let mut d = vec![0u8; 8];
        let key: Vec<u8> = "OriginalFilename\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        d.extend(&key);
        while !d.len().is_multiple_of(4) {
            d.push(0);
        }
        d.extend("OptiScaler.dll\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(version_string(&d, "OriginalFilename").as_deref(), Some("OptiScaler.dll"));
        assert_eq!(version_string(&d, "ProductName"), None);
    }

    /// The key as a plain string in the program's data, before the version resource, is not the value.
    #[test]
    fn version_strings_come_from_the_version_resource() {
        let u = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let pad = |d: &mut Vec<u8>| {
            while !d.len().is_multiple_of(4) {
                d.push(0);
            }
        };
        let mut d = vec![0u8; 4];
        d.extend(u("ProductName\0LegalCopyright\0"));
        pad(&mut d);
        d.extend([0u8; 6]);
        d.extend(u("VS_VERSION_INFO\0"));
        pad(&mut d);
        d.extend([0u8; 6]);
        d.extend(u("ProductName\0"));
        pad(&mut d);
        d.extend(u("OpenRR\0"));
        assert_eq!(version_string(&d, "ProductName").as_deref(), Some("OpenRR"));
    }
}
