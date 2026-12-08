//! Mojang's version manifest, the client jar download, and the cache.
//!
//! Three documents are involved and each is checked against the hash published
//! by the one above it:
//!
//! 1. `version_manifest_v2.json` lists `1.8.9` and the URL of its version JSON.
//! 2. `1.8.9.json` lists `downloads.client` (URL, size, SHA1).
//! 3. `client.jar` is downloaded and its SHA1 must equal that value.
//!
//! Nothing is committed: the cache lives under a gitignored `.cache/` at the
//! workspace root (or `$RSCRAFT_MC_CACHE`). A hash mismatch deletes the partial
//! download and fails; a cached jar is re-hashed every run and replaced if it no
//! longer matches.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::sha1::{Sha1, sha1_file, sha1_hex};

/// Mojang's current version manifest.
pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

/// The version this crate bakes.
pub const DEFAULT_VERSION: &str = "1.8.9";

/// Hard cap on any single download. The 1.8.9 client jar is ~8.5 MB; this is
/// only here so a wrong URL cannot fill a disk.
pub const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;

const MANIFEST_FILE: &str = "version_manifest_v2.json";

/// One entry from `versions[]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionEntry {
    pub id: String,
    /// `release` or `snapshot`.
    pub kind: String,
    /// Where the version JSON lives.
    pub url: String,
    /// SHA1 of the version JSON, when the manifest publishes one.
    pub sha1: Option<String>,
}

/// `version_manifest_v2.json`.
#[derive(Clone, Debug, Default)]
pub struct Manifest {
    pub latest_release: Option<String>,
    pub latest_snapshot: Option<String>,
    pub versions: Vec<VersionEntry>,
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("manifest: {e}")))?;
        let versions = value
            .get("versions")
            .and_then(Value::as_array)
            .ok_or_else(|| Error::Json("manifest has no versions array".into()))?;

        let mut entries = Vec::with_capacity(versions.len());
        for item in versions {
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::Json("manifest version has no id".into()))?;
            let url = item
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::Json(format!("manifest version {id} has no url")))?;
            entries.push(VersionEntry {
                id: id.to_owned(),
                kind: item
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned(),
                url: url.to_owned(),
                sha1: item.get("sha1").and_then(Value::as_str).map(str::to_owned),
            });
        }

        let latest = value.get("latest");
        Ok(Self {
            latest_release: latest
                .and_then(|l| l.get("release"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            latest_snapshot: latest
                .and_then(|l| l.get("snapshot"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            versions: entries,
        })
    }

    pub fn find(&self, id: &str) -> Option<&VersionEntry> {
        self.versions.iter().find(|entry| entry.id == id)
    }
}

/// A file Mojang publishes: URL, size and SHA1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

/// `1.8.9.json`, reduced to what asset baking needs.
#[derive(Clone, Debug)]
pub struct VersionJson {
    pub id: Option<String>,
    pub client: Download,
}

impl VersionJson {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("version json: {e}")))?;
        let client = value
            .get("downloads")
            .and_then(|d| d.get("client"))
            .ok_or_else(|| Error::Json("version json has no downloads.client".into()))?;
        let field = |name: &str| {
            client
                .get(name)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| Error::Json(format!("downloads.client has no {name}")))
        };
        Ok(Self {
            id: value.get("id").and_then(Value::as_str).map(str::to_owned),
            client: Download {
                sha1: field("sha1")?,
                size: client.get("size").and_then(Value::as_u64).unwrap_or(0),
                url: field("url")?,
            },
        })
    }
}

/// Where downloaded Mojang files live.
#[derive(Clone, Debug)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `$RSCRAFT_MC_CACHE`, else `.cache/minecraft` at the workspace root.
    pub fn from_env() -> Self {
        Self::new(default_cache_dir())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_FILE)
    }

    pub fn version_dir(&self, version: &str) -> PathBuf {
        self.root.join(version)
    }

    pub fn version_json_path(&self, version: &str) -> PathBuf {
        self.version_dir(version).join(format!("{version}.json"))
    }

    pub fn jar_path(&self, version: &str) -> PathBuf {
        self.version_dir(version).join("client.jar")
    }
}

/// The cache root, resolved without touching the network.
pub fn default_cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RSCRAFT_MC_CACHE") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut dir: &Path = &cwd;
    loop {
        let cargo = dir.join("Cargo.toml");
        if let Ok(text) = fs::read_to_string(&cargo) {
            let workspace = text
                .lines()
                .any(|line| line.trim_start().starts_with("[workspace]"));
            if workspace {
                return dir.join(".cache").join("minecraft");
            }
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => break,
        }
    }
    cwd.join(".cache").join("minecraft")
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(120))
        .user_agent(concat!("rscraft-assets/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// GET a small document into memory, with the size cap.
pub fn fetch_bytes(url: &str) -> Result<Vec<u8>> {
    let response = agent()
        .get(url)
        .call()
        .map_err(|e| Error::Http(format!("{url}: {e}")))?;
    let mut reader = response.into_reader().take(MAX_DOWNLOAD_BYTES + 1);
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(Error::TooLarge {
            url: url.to_owned(),
            limit: MAX_DOWNLOAD_BYTES,
        });
    }
    Ok(bytes)
}

/// Download progress, in bytes.
///
/// `total` is the size the version JSON publishes; some servers report 0 when
/// the size is unknown. Callers can use it to draw a progress bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// Expected total size, or 0 when unknown.
    pub total: u64,
}

/// Stream a URL into `dest`, hashing as it goes. Returns the file's SHA1.
fn download_to(
    url: &str,
    dest: &Path,
    total: u64,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<String> {
    let response = agent()
        .get(url)
        .call()
        .map_err(|e| Error::Http(format!("{url}: {e}")))?;
    let mut reader = response.into_reader().take(MAX_DOWNLOAD_BYTES + 1);
    let mut file = fs::File::create(dest)?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    on_progress(Progress { downloaded, total });
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        if downloaded > MAX_DOWNLOAD_BYTES {
            return Err(Error::TooLarge {
                url: url.to_owned(),
                limit: MAX_DOWNLOAD_BYTES,
            });
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        on_progress(Progress { downloaded, total });
    }
    file.flush()?;
    Ok(hasher.hexdigest())
}

/// Write `bytes` to `path` by way of a sibling temp file and `rename`.
///
/// The manifest and version JSON are read on the next launch, so a process kill
/// mid-write must not leave a truncated file behind: a truncated manifest used
/// to fail parsing forever. `rename` is atomic on POSIX filesystems.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("cache");
    let tmp = path.with_file_name(format!(
        ".{name}.tmp.{}.{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e.into())
        }
    }
}

/// Read the cached manifest, refetching when it is missing, corrupt, or does not
/// list `version`.
///
/// `fetch` is injected so the corruption path is testable without a network.
fn load_manifest_with(
    path: &Path,
    version: &str,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Manifest> {
    if let Ok(bytes) = fs::read(path) {
        if let Ok(manifest) = Manifest::parse(&bytes) {
            if manifest.find(version).is_some() {
                return Ok(manifest);
            }
        }
        // Corrupt or stale: fall through and replace it.
    }
    let bytes = fetch(VERSION_MANIFEST_URL)?;
    let manifest = Manifest::parse(&bytes)?;
    write_atomic(path, &bytes)?;
    Ok(manifest)
}

fn load_manifest(cache: &Cache, version: &str) -> Result<Manifest> {
    load_manifest_with(&cache.manifest_path(), version, &mut fetch_bytes)
}

/// Read the cached version JSON, refetching when it is missing, does not match
/// its SHA1, or does not parse.
fn load_version_json_with(
    path: &Path,
    entry: &VersionEntry,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    if let Ok(bytes) = fs::read(path) {
        let sha_ok = match &entry.sha1 {
            Some(expected) => sha1_hex(&bytes).eq_ignore_ascii_case(expected),
            None => true,
        };
        if sha_ok && VersionJson::parse(&bytes).is_ok() {
            return Ok(bytes);
        }
    }
    let fresh = fetch(&entry.url)?;
    if let Some(expected) = &entry.sha1 {
        let actual = sha1_hex(&fresh);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(Error::Sha1Mismatch {
                expected: expected.clone(),
                actual,
            });
        }
    }
    // Parse before caching, so a broken response is never written.
    VersionJson::parse(&fresh)?;
    write_atomic(path, &fresh)?;
    Ok(fresh)
}

/// Make sure the client jar for `version` is in the cache, verified.
///
pub fn ensure_client_jar(cache: &Cache, version: &str) -> Result<PathBuf> {
    ensure_client_jar_with_progress(cache, version, &mut |_| {})
}

/// Like [`ensure_client_jar`], reporting download progress.
///
/// The callback runs on the calling thread while the jar streams to disk; the
/// manifest and version JSON are small and reported as `Preparing` by callers
/// before the first byte. A cached jar that already matches its SHA1 never
/// downloads, so the callback may not fire at all.
pub fn ensure_client_jar_with_progress(
    cache: &Cache,
    version: &str,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf> {
    fs::create_dir_all(cache.version_dir(version))?;

    // 1. Manifest. A cached file is used only if it parses and lists the
    //    version; otherwise it is refetched and replaced atomically.
    let manifest = load_manifest(cache, version)?;
    let entry = manifest
        .find(version)
        .cloned()
        .ok_or_else(|| Error::VersionNotFound(version.to_owned()))?;

    // 2. Version JSON, checked against the manifest's own SHA1 (and re-parsed
    //    on load so a truncated cache is refetched).
    let version_path = cache.version_json_path(version);
    let version_bytes = load_version_json_with(&version_path, &entry, &mut fetch_bytes)?;
    let version_json = VersionJson::parse(&version_bytes)?;
    let client = &version_json.client;

    // 3. Jar.
    let jar = cache.jar_path(version);
    if jar.is_file() {
        let actual = sha1_file(&jar)?;
        if actual.eq_ignore_ascii_case(&client.sha1) {
            return Ok(jar);
        }
        // A truncated or tampered jar is never used.
        fs::remove_file(&jar)?;
    }

    let part = jar.with_extension("jar.part");
    let actual = match download_to(&client.url, &part, client.size, on_progress) {
        Ok(actual) => actual,
        Err(e) => {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    };
    if !actual.eq_ignore_ascii_case(&client.sha1) {
        let _ = fs::remove_file(&part);
        return Err(Error::Sha1Mismatch {
            expected: client.sha1.clone(),
            actual,
        });
    }
    fs::rename(&part, &jar)?;
    Ok(jar)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"{
        "latest": { "release": "1.21.4", "snapshot": "25w02a" },
        "versions": [
            { "id": "1.21.4", "type": "release", "url": "https://example/1.21.4.json",
              "sha1": "aaaa", "complianceLevel": 1 },
            { "id": "1.8.9", "type": "release",
              "url": "https://piston-meta.mojang.com/v1/packages/d546f1707a3f2b7d034eece5ea2e311eda875787/1.8.9.json",
              "sha1": "d546f1707a3f2b7d034eece5ea2e311eda875787" }
        ]
    }"#;

    #[test]
    fn finds_1_8_9_and_keeps_its_version_json_hash() {
        let manifest = Manifest::parse(MANIFEST.as_bytes()).unwrap();
        assert_eq!(manifest.latest_release.as_deref(), Some("1.21.4"));
        let entry = manifest.find("1.8.9").unwrap();
        assert_eq!(entry.kind, "release");
        assert_eq!(
            entry.sha1.as_deref(),
            Some("d546f1707a3f2b7d034eece5ea2e311eda875787")
        );
        assert!(manifest.find("1.7.10").is_none());
    }

    #[test]
    fn version_json_exposes_the_client_download() {
        let json = r#"{
            "id": "1.8.9",
            "downloads": {
                "client": {
                    "sha1": "3870888a6c3d349d3771a3e9d16c9bf5e076b908",
                    "size": 8461484,
                    "url": "https://launcher.mojang.com/v1/objects/3870888a6c3d349d3771a3e9d16c9bf5e076b908/client.jar"
                }
            }
        }"#;
        let version = VersionJson::parse(json.as_bytes()).unwrap();
        assert_eq!(version.id.as_deref(), Some("1.8.9"));
        assert_eq!(version.client.size, 8_461_484);
        assert_eq!(
            version.client.sha1,
            "3870888a6c3d349d3771a3e9d16c9bf5e076b908"
        );
    }

    #[test]
    fn cache_layout_is_versioned() {
        let cache = Cache::new("/tmp/rscraft-cache");
        assert_eq!(
            cache.jar_path("1.8.9"),
            Path::new("/tmp/rscraft-cache/1.8.9/client.jar")
        );
        assert_eq!(
            cache.version_json_path("1.8.9"),
            Path::new("/tmp/rscraft-cache/1.8.9/1.8.9.json")
        );
        assert_eq!(
            cache.manifest_path(),
            Path::new("/tmp/rscraft-cache/version_manifest_v2.json")
        );
    }

    #[test]
    fn the_default_cache_is_outside_the_source_tree() {
        // Whatever the resolution, it must not be a path a `git add` would pick
        // up from the crate: it is either the env override, a `.cache` dir, or
        // under `target`.
        let dir = default_cache_dir();
        let text = dir.to_string_lossy();
        assert!(
            text.contains(".cache")
                || text.contains("target")
                || std::env::var_os("RSCRAFT_MC_CACHE").is_some(),
            "{text}"
        );
    }

    #[test]
    fn atomic_writes_replace_the_file_and_leave_no_temp() {
        let dir = std::env::temp_dir().join(format!("rscraft-atomic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("manifest.json");

        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");

        let leftovers = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .count();
        assert_eq!(leftovers, 0, "temp files remain");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_cached_manifest_is_refetched_and_replaced() {
        let dir = std::env::temp_dir().join(format!("rscraft-manifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(MANIFEST_FILE);
        fs::write(&path, b"{ truncated, not json").unwrap();

        let mut calls = 0;
        let manifest = load_manifest_with(&path, "1.8.9", &mut |url| {
            assert_eq!(url, VERSION_MANIFEST_URL);
            calls += 1;
            Ok(MANIFEST.as_bytes().to_vec())
        })
        .unwrap();
        assert_eq!(calls, 1, "the corrupt cache must be refetched once");
        assert!(manifest.find("1.8.9").is_some());
        assert_eq!(fs::read(&path).unwrap(), MANIFEST.as_bytes());

        // The rewritten cache is used on the next load, with no fetch.
        let mut second_calls = 0;
        load_manifest_with(&path, "1.8.9", &mut |_| {
            second_calls += 1;
            Ok(Vec::new())
        })
        .unwrap();
        assert_eq!(second_calls, 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
