//! Fetches firmware for the QK61 V2 and checks it byte for byte: Fidoo's and the newer of the factory's from the page
//! of the app, the older of the factory's from CIDOO's own site.
//! The app never flashes anything itself: it hands over a verified file and explains the steps.

use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const MAX_DOWNLOAD: u64 = 4 << 20;
/// The checksum of the Fidoo firmware. Only the published builds of the app know it, see `build.yml`.
const OWN_SHA: Option<&str> = option_env!("FIDOO_FIRMWARE_SHA");
/// Year after 2000, month and day of the Fidoo firmware that belongs to this version of the app.
const OWN_DATE: &str = env!("FIDOO_FIRMWARE_DATE");

const PROJECT: &str = env!("CARGO_PKG_REPOSITORY");

/// The versions of the factory's firmware that can go back into a QK61 V2, the newer one first. CIDOO has published
/// only the older one and calls it V0102. The newer one was read out of a keyboard that was sold with it.
pub const FACTORY: [u16; 2] = [0x0006, 0x0002];

/// The way QMK writes a version from the USB descriptor.
pub fn dotted(version: u16) -> String {
    format!("{:x}.{:x}.{:x}", version >> 8, version >> 4 & 15, version & 15)
}

/// A file with firmware, known by its checksum.
pub struct Image {
    url: String,
    /// The checksum of the archive around it, if there is one.
    archive: Option<&'static str>,
    sha: &'static str,
    file: &'static str,
}

pub fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// The date of the Fidoo firmware of this version, as the keyboard tells it.
pub fn own_date() -> [u8; 3] {
    let mut parts = OWN_DATE.split('-').map(|n| n.parse().unwrap_or(0));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}

impl Image {
    /// One of the versions in `FACTORY`.
    pub fn factory(version: u16) -> Image {
        if version == FACTORY[0] {
            // It has a release of its own, so it stays where it is when the app gets new versions.
            return Image {
                url: format!("{PROJECT}/releases/download/qk61-v2-0.0.6/cidoo-qk61-v2-0.0.6.bin"),
                archive: None,
                sha: "f98a77ce8ea8d30349b5c9907ecd02193a25e0396835ea35fb8849b08d7d9ffe",
                file: "QK61_V2_factory_0.0.6.bin",
            };
        }
        Image {
            url: "https://cdn.shopify.com/s/files/1/0691/8337/3602/files/CIDOO_QK61_V2.zip?v=1731547682".into(),
            archive: Some("bcaeeaf347a73a9726d020f4f98579f5ba1ec7ca7dd29f393b2f1c23cbb01d5a"),
            sha: "6261c3673ee6e7cc14bb7f6801ed8e637f2a882c85a7fdedd86537a5a64e0ba2",
            file: "QK61_V2_factory_V0102_20241107.bin",
        }
    }

    pub fn own() -> Option<Image> {
        const FILE: &str = "fidoo-firmware-qk61-v2.bin";
        let sha = OWN_SHA.filter(|s| s.len() == 64)?;
        let version = env!("CARGO_PKG_VERSION");
        Some(Image { url: format!("{PROJECT}/releases/download/v{version}/{FILE}"), archive: None, sha, file: FILE })
    }

    /// A file from an earlier download, if it is still intact.
    fn ready(&self, path: &Path) -> bool {
        std::fs::read(path).is_ok_and(|d| sha(&d) == self.sha)
    }

    /// Gives a verified file in the `firmware` folder of the app.
    pub fn fetch(&self, dir: &Path) -> Result<PathBuf, String> {
        let dir = dir.join("firmware");
        let path = dir.join(self.file);
        if self.ready(&path) {
            return Ok(path);
        }
        let firmware = self.unpack(download(&self.url)?)?;
        crate::store::put(&path, &firmware).map_err(|e| e.to_string())?;
        if self.ready(&path) { Ok(path) } else { Err("saved file is damaged".into()) }
    }

    fn unpack(&self, data: Vec<u8>) -> Result<Vec<u8>, String> {
        let Some(archive) = self.archive else {
            return if sha(&data) == self.sha { Ok(data) } else { Err("checksum does not match".into()) };
        };
        if sha(&data) != archive {
            return Err("checksum of the archive does not match".into());
        }
        let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut data = Vec::new();
            let file = zip.by_index(i).map_err(|e| e.to_string())?;
            file.take(MAX_DOWNLOAD).read_to_end(&mut data).map_err(|e| e.to_string())?;
            if sha(&data) == self.sha {
                return Ok(data);
            }
        }
        Err("firmware is missing from the archive".into())
    }
}

/// Puts the factory's firmware on the disk, the newer one if it can be had. This comes before anything else goes into
/// the keyboard, so the way back is there even without the internet.
pub fn way_back(dir: &Path) -> Result<PathBuf, String> {
    let [newer, older] = FACTORY.map(Image::factory);
    newer.fetch(dir).or_else(|_| older.fetch(dir))
}

/// Fetches files from the web. A slow connection may take its time, but a silent one is given up.
pub fn agent(follow: bool) -> ureq::Agent {
    // The aws-lc provider needs a C toolchain with an assembler, ring builds everywhere.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(provider).build();
    let limit = Some(Duration::from_secs(20));
    let config = ureq::Agent::config_builder().tls_config(tls).timeout_connect(limit).timeout_recv_response(limit);
    let config = config.timeout_per_read(limit).max_redirects_will_error(follow);
    config.max_redirects(if follow { 10 } else { 0 }).build().into()
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let mut reply = agent(true).get(url).call().map_err(|e| e.to_string())?;
    reply.body_mut().with_config().limit(MAX_DOWNLOAD).read_to_vec().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_is_refused() {
        let [newer, older] = FACTORY.map(Image::factory);
        assert!(newer.unpack(b"something else".to_vec()).is_err() && older.unpack(b"PK something else".to_vec()).is_err());
        let bare = Image { archive: None, ..older };
        assert!(bare.unpack(b"something else".to_vec()).is_err());
        let known = Image { sha: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824", ..bare };
        assert_eq!(known.unpack(b"hello".to_vec()).unwrap(), b"hello");
    }

    #[test]
    fn the_date_of_the_firmware_is_known() {
        let [year, month, day] = own_date();
        assert!(year >= 26 && (1..=12).contains(&month) && (1..=31).contains(&day), "{OWN_DATE}");
    }

    /// Needs the network: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_files_still_download_and_match() {
        let dir = std::env::temp_dir().join(format!("fidoo-firmware-{}", std::process::id()));
        for image in FACTORY.map(Image::factory).into_iter().chain(Image::own()) {
            assert!(image.fetch(&dir).unwrap().is_file());
        }
    }
}
