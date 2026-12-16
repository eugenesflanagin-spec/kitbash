// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Authenticode integrity check for Windows PE files (DLL/EXE).
//!
//! Recomputes the image hash the signer covered (the whole file minus the
//! checksum field, the certificate-table directory entry and the certificate
//! data) and compares it with the digest stored in the embedded signature.
//! A mismatch means the file was changed after it was signed. This checks
//! integrity only: the certificate chain is reported (organisation names) but
//! not validated against a trust store.

use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SigStatus {
    /// Digest matches: unmodified since signing.
    Intact { algorithm: String, organizations: Vec<String> },
    /// Digest differs: modified after signing.
    Modified { algorithm: String, organizations: Vec<String> },
    /// No certificate table at all.
    Unsigned,
    /// Signed, but with a digest kitbash can't recompute (e.g. SHA-1).
    Unchecked { reason: String, organizations: Vec<String> },
}

impl SigStatus {
    pub fn summary(&self) -> String {
        let orgs = |o: &[String]| if o.is_empty() { String::new() } else { format!(" (signer chain: {})", o.join(", ")) };
        match self {
            SigStatus::Intact { algorithm, organizations } => {
                format!("intact: unmodified since signing [{algorithm}]{}", orgs(organizations))
            }
            SigStatus::Modified { algorithm, organizations } => {
                format!("MODIFIED after signing [{algorithm}]{}", orgs(organizations))
            }
            SigStatus::Unsigned => "unsigned: no signature to check".into(),
            SigStatus::Unchecked { reason, organizations } => format!("signed, not checked: {reason}{}", orgs(organizations)),
        }
    }
}

const SPC_INDIRECT_DATA: &[u8] = &[0x06, 0x0a, 0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02, 0x01, 0x04];
const ORG_NAME_OID: &[u8] = &[0x06, 0x03, 0x55, 0x04, 0x0a];
/// (name, DER-encoded OID, digest length)
const DIGESTS: &[(&str, &[u8], usize)] = &[
    ("sha256", &[0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01], 32),
    ("sha384", &[0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02], 48),
    ("sha512", &[0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03], 64),
    ("sha1", &[0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a], 20),
];

fn u16le(d: &[u8], o: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(d.get(o..o + 2).context("truncated PE")?.try_into()?) as usize)
}
fn u32le(d: &[u8], o: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(d.get(o..o + 4).context("truncated PE")?.try_into()?) as usize)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Organisation names (X.509 O=) found anywhere in the certificate blob.
fn organizations(blob: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while let Some(p) = find(&blob[i..], ORG_NAME_OID) {
        let at = i + p + ORG_NAME_OID.len();
        // string tag (UTF8String / PrintableString / ...) then a short length
        if let (Some(_tag), Some(&len)) = (blob.get(at), blob.get(at + 1)) {
            if len < 0x80 {
                if let Some(s) = blob.get(at + 2..at + 2 + len as usize) {
                    let s = String::from_utf8_lossy(s).to_string();
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
        }
        i = at;
    }
    out
}

pub fn check_bytes(data: &[u8]) -> Result<SigStatus> {
    ensure!(data.get(0..2) == Some(b"MZ"), "not a Windows PE file (no MZ header)");
    let pe = u32le(data, 0x3c)?;
    ensure!(data.get(pe..pe + 4) == Some(b"PE\0\0"), "not a Windows PE file (no PE signature)");
    let opt = pe + 24;
    let magic = u16le(data, opt)?;
    let dirs = match magic {
        0x10b => opt + 96,  // PE32
        0x20b => opt + 112, // PE32+
        m => bail!("unknown optional-header magic {m:#x}"),
    };
    let checksum = opt + 64;
    let secdir = dirs + 4 * 8; // IMAGE_DIRECTORY_ENTRY_SECURITY
    let (cert_off, cert_len) = (u32le(data, secdir)?, u32le(data, secdir + 4)?);
    if cert_off == 0 || cert_len == 0 {
        return Ok(SigStatus::Unsigned);
    }
    ensure!(cert_off + cert_len <= data.len() && cert_len > 8, "certificate table points outside the file");
    // the signed digest covers everything up to the certificate table, which must come after the headers
    ensure!(cert_off >= secdir + 8, "certificate table overlaps the PE headers (malformed file)");
    let blob = &data[cert_off + 8..cert_off + cert_len];
    let orgs = organizations(blob);
    let Some(spc) = find(blob, SPC_INDIRECT_DATA) else {
        return Ok(SigStatus::Unchecked { reason: "no Authenticode content in the signature".into(), organizations: orgs });
    };
    let window = &blob[spc..blob.len().min(spc + 400)];
    for (name, oid, n) in DIGESTS {
        let mut pat = oid.to_vec();
        pat.extend_from_slice(&[0x05, 0x00, 0x04, *n as u8]);
        let found = find(window, &pat).map(|p| (p, pat.len())).or_else(|| {
            let mut pat2 = oid.to_vec();
            pat2.extend_from_slice(&[0x04, *n as u8]);
            find(window, &pat2).map(|p| (p, pat2.len()))
        });
        let Some((p, l)) = found else { continue };
        let signed = window.get(p + l..p + l + n).context("truncated digest")?;
        let parts: [&[u8]; 3] = [&data[..checksum], &data[checksum + 4..secdir], &data[secdir + 8..cert_off]];
        let actual: Vec<u8> = match *name {
            "sha256" => parts.iter().fold(Sha256::new(), |h, p| h.chain_update(p)).finalize().to_vec(),
            "sha384" => parts.iter().fold(Sha384::new(), |h, p| h.chain_update(p)).finalize().to_vec(),
            "sha512" => parts.iter().fold(Sha512::new(), |h, p| h.chain_update(p)).finalize().to_vec(),
            other => {
                return Ok(SigStatus::Unchecked { reason: format!("{other} digest not supported"), organizations: orgs })
            }
        };
        let algorithm = name.to_string();
        return Ok(if actual == signed {
            SigStatus::Intact { algorithm, organizations: orgs }
        } else {
            SigStatus::Modified { algorithm, organizations: orgs }
        });
    }
    Ok(SigStatus::Unchecked { reason: "digest algorithm not recognised".into(), organizations: orgs })
}

pub fn check(path: &Path) -> Result<SigStatus> {
    let data = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    check_bytes(&data)
}

/// True for file names worth checking (Windows executables / libraries).
pub fn is_pe_name(name: &str) -> bool {
    let n = name.to_lowercase();
    [".dll", ".exe", ".sys", ".asi", ".addon64", ".addon32"].iter().any(|e| n.ends_with(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal PE32+ header with an empty data-directory table.
    fn tiny_pe() -> Vec<u8> {
        let mut d = vec![0u8; 0x200];
        d[0..2].copy_from_slice(b"MZ");
        d[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        d[0x80..0x84].copy_from_slice(b"PE\0\0");
        d[0x98..0x9a].copy_from_slice(&0x20bu16.to_le_bytes());
        d
    }

    #[test]
    fn unsigned_and_garbage() {
        assert_eq!(check_bytes(&tiny_pe()).unwrap(), SigStatus::Unsigned);
        assert!(check_bytes(b"not a pe at all").is_err());
    }

    #[test]
    fn detects_modification() {
        // Build a fake "signed" PE whose stored digest equals the real one,
        // then flip a byte and expect Modified.
        let mut d = tiny_pe();
        let opt = 0x98;
        let secdir = opt + 112 + 4 * 8;
        let cert_off = d.len();
        let parts = [&d[..opt + 64], &d[opt + 68..secdir], &d[secdir + 8..cert_off]];
        let digest = parts.iter().fold(Sha256::new(), |h, p| h.chain_update(p)).finalize();
        let mut blob = SPC_INDIRECT_DATA.to_vec();
        blob.extend_from_slice(DIGESTS[0].1);
        blob.extend_from_slice(&[0x05, 0x00, 0x04, 0x20]);
        blob.extend_from_slice(&digest);
        let mut cert = ((blob.len() + 8) as u32).to_le_bytes().to_vec();
        cert.extend_from_slice(&[0x00, 0x02, 0x02, 0x00]);
        cert.extend_from_slice(&blob);
        d[secdir..secdir + 4].copy_from_slice(&(cert_off as u32).to_le_bytes());
        d[secdir + 4..secdir + 8].copy_from_slice(&(cert.len() as u32).to_le_bytes());
        d.extend_from_slice(&cert);
        assert!(matches!(check_bytes(&d).unwrap(), SigStatus::Intact { .. }));
        d[0x150] ^= 1;
        assert!(matches!(check_bytes(&d).unwrap(), SigStatus::Modified { .. }));
    }

    /// A crafted file whose certificate table starts inside the headers (before the security directory ends) is an
    /// error, not a panic (`verify-sig`, `dlss show` and `nr assemble --dlssd` all read untrusted DLLs).
    #[test]
    fn certificate_table_inside_the_headers_is_an_error() {
        let mut d = tiny_pe();
        let secdir = 0x98 + 112 + 4 * 8;
        let mut blob = SPC_INDIRECT_DATA.to_vec();
        blob.extend_from_slice(DIGESTS[0].1);
        blob.extend_from_slice(&[0x05, 0x00, 0x04, 0x20]);
        blob.extend_from_slice(&[0u8; 32]);
        let cert_off = 0x100; // before secdir + 8
        assert!(cert_off < secdir + 8);
        d[cert_off + 8..cert_off + 8 + blob.len()].copy_from_slice(&blob);
        d[secdir..secdir + 4].copy_from_slice(&(cert_off as u32).to_le_bytes());
        d[secdir + 4..secdir + 8].copy_from_slice(&((blob.len() + 8) as u32).to_le_bytes());
        let e = check_bytes(&d).unwrap_err();
        assert!(format!("{e:#}").contains("malformed"), "{e:#}");
    }
}
