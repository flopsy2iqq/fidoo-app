//! Fetches the factory firmware for the QK61 V2 from CIDOO's own site and checks it byte for byte.
//! The app never flashes anything itself: it hands over a verified file and explains the steps.

use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const URL: &str = "https://cdn.shopify.com/s/files/1/0691/8337/3602/files/CIDOO_QK61_V2.zip?v=1731547682";
const ARCHIVE_SHA: &str = "bcaeeaf347a73a9726d020f4f98579f5ba1ec7ca7dd29f393b2f1c23cbb01d5a";
const FIRMWARE_SHA: &str = "6261c3673ee6e7cc14bb7f6801ed8e637f2a882c85a7fdedd86537a5a64e0ba2";
const FILE_NAME: &str = "QK61_V2_factory_V0102_20241107.bin";
const MAX_DOWNLOAD: u64 = 4 << 20;

fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn path_in(dir: &Path) -> PathBuf {
    dir.join("factory").join(FILE_NAME)
}

/// A file from an earlier download, if it is still intact.
pub fn ready(dir: &Path) -> Option<PathBuf> {
    let path = path_in(dir);
    std::fs::read(&path).is_ok_and(|d| sha(&d) == FIRMWARE_SHA).then_some(path)
}

pub fn fetch(dir: &Path) -> Result<PathBuf, String> {
    if let Some(path) = ready(dir) {
        return Ok(path);
    }
    // The aws-lc provider needs a C toolchain with an assembler, ring builds everywhere.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(provider).build();
    let agent: ureq::Agent =
        ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(Duration::from_secs(60))).build().into();
    let mut reply = agent.get(URL).call().map_err(|e| e.to_string())?;
    let archive = reply.body_mut().with_config().limit(MAX_DOWNLOAD).read_to_vec().map_err(|e| e.to_string())?;
    let firmware = unpack(&archive)?;
    let path = path_in(dir);
    let save = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(dir))?;
        std::fs::write(&path, &firmware)
    };
    save().map_err(|e| e.to_string())?;
    ready(dir).ok_or_else(|| "saved file is damaged".into())
}

fn unpack(archive: &[u8]) -> Result<Vec<u8>, String> {
    if sha(archive) != ARCHIVE_SHA {
        return Err("checksum of the archive does not match".into());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut data = Vec::new();
        let file = zip.by_index(i).map_err(|e| e.to_string())?;
        file.take(MAX_DOWNLOAD).read_to_end(&mut data).map_err(|e| e.to_string())?;
        if sha(&data) == FIRMWARE_SHA {
            return Ok(data);
        }
    }
    Err("firmware is missing from the archive".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_changed_archive_is_refused() {
        assert!(super::unpack(b"PK something else").is_err());
    }

    /// Needs the network: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_file_still_downloads_and_matches() {
        let dir = std::env::temp_dir().join(format!("fidoo-factory-{}", std::process::id()));
        assert!(super::fetch(&dir).unwrap().is_file());
    }
}
