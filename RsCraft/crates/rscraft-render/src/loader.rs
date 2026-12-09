//! Background load of the client jar and its texture bake.
//!
//! On Android the first run has no jar, so the download happens *after* the
//! window exists and the frame loop draws a progress screen while a worker
//! thread streams the file (SHA1-checked by [`rscraft_assets`]), bakes the
//! atlas and hands back [`Textures`]. Desktop uses the same path so the code is
//! shared; a cached jar finishes before the first frame is noticeable.
//!
//! Nothing Mojang-owned is ever written into the APK: the jar is downloaded at
//! runtime into app storage (Android) or the workspace cache (desktop).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use rscraft_assets::{Cache, DEFAULT_VERSION, ensure_client_jar_with_progress};

use crate::textures::Textures;

/// What the loader is doing, for the progress screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Resolving the manifest / version JSON, or waiting to start.
    Preparing,
    /// Streaming the client jar.
    Downloading {
        /// Bytes received so far.
        downloaded: u64,
        /// Expected size from the version JSON, or 0 when unknown.
        total: u64,
    },
    /// Reading models and packing the atlas.
    Baking,
    /// Finished; the result is waiting in `poll`.
    Ready,
    /// Failed; the renderer keeps its flat-colour fallback.
    Failed(String),
}

impl Stage {
    /// Fraction complete in `0..=1`, for a progress bar.
    pub fn fraction(&self) -> f32 {
        match self {
            Stage::Downloading { downloaded, total } if *total > 0 => {
                (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
            }
            Stage::Ready => 1.0,
            _ => 0.0,
        }
    }
}

pub(crate) struct Shared {
    stage: Stage,
    result: Option<Result<Textures, String>>,
}

/// A background asset load.
pub struct Loader {
    shared: Arc<Mutex<Shared>>,
}

impl Loader {
    /// Start loading from `cache_root` on a worker thread.
    pub fn start(cache_root: PathBuf) -> Self {
        Self::start_with(cache_root, load)
    }

    /// The implementation behind [`Self::start`], with the load body injected so
    /// a panicking load can be tested. Any panic or spawn failure becomes a
    /// `Stage::Failed` result; it can never leave the caller waiting forever.
    pub(crate) fn start_with<F>(cache_root: PathBuf, loader: F) -> Self
    where
        F: FnOnce(&Path, &Arc<Mutex<Shared>>) -> Result<Textures, String> + Send + 'static,
    {
        let shared = Arc::new(Mutex::new(Shared {
            stage: Stage::Preparing,
            result: None,
        }));
        let worker = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name("rscraft-assets".into())
            .spawn(move || {
                // A panic in the bake (or in a dependency) must still produce a
                // result, otherwise the app would show the progress screen
                // forever.
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    loader(&cache_root, &worker)
                }))
                .unwrap_or_else(|_| Err("the asset loader panicked".to_string()));
                let mut guard = lock(&worker);
                guard.stage = match &outcome {
                    Ok(_) => Stage::Ready,
                    Err(e) => Stage::Failed(e.clone()),
                };
                guard.result = Some(outcome);
            });
        if let Err(e) = spawned {
            // A failed spawn has no worker to write the result, so write it
            // here: the UI then falls back to flat colours instead of waiting.
            let message = format!("cannot start the asset loader thread: {e}");
            let mut guard = lock(&shared);
            guard.stage = Stage::Failed(message.clone());
            guard.result = Some(Err(message));
        }
        Self { shared }
    }

    /// The current stage (cheap; the UI reads it every frame).
    pub fn stage(&self) -> Stage {
        lock(&self.shared).stage.clone()
    }

    /// Take the finished result, once.
    pub fn poll(&self) -> Option<Result<Textures, String>> {
        lock(&self.shared).result.take()
    }
}

/// Lock the shared state, recovering from a poisoned mutex instead of panicking.
fn lock(shared: &Arc<Mutex<Shared>>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn load(cache_root: &Path, shared: &Arc<Mutex<Shared>>) -> Result<Textures, String> {
    log::info!(
        "assets: preparing the jar cache at {}",
        cache_root.display()
    );
    let cache = Cache::new(cache_root);
    let jar = ensure_client_jar_with_progress(&cache, DEFAULT_VERSION, &mut |progress| {
        if let Ok(mut guard) = shared.lock() {
            guard.stage = Stage::Downloading {
                downloaded: progress.downloaded,
                total: progress.total,
            };
        }
    })
    .map_err(|e| e.to_string())?;
    log::info!("assets: client jar ready at {}", jar.display());
    if let Ok(mut guard) = shared.lock() {
        guard.stage = Stage::Baking;
    }
    log::info!("assets: baking the atlas");
    let textures = Textures::from_jar(&jar).map_err(|e| e.to_string())?;
    log::info!(
        "assets: atlas baked ({}x{})",
        textures.width(),
        textures.height()
    );
    Ok(textures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_load_reports_the_error_and_never_readies() {
        // A cache root under a file can never be created as a directory.
        let file = std::env::temp_dir().join(format!("rscraft-loader-{}", std::process::id()));
        std::fs::write(&file, b"not a directory").unwrap();
        let loader = Loader::start(file.join("cache"));
        let mut result = None;
        for _ in 0..200 {
            if let Some(r) = loader.poll() {
                result = Some(r);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let result = result.expect("the loader finished");
        assert!(result.is_err());
        assert!(matches!(loader.stage(), Stage::Failed(_)));
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn the_fraction_is_between_zero_and_one() {
        assert_eq!(Stage::Preparing.fraction(), 0.0);
        assert_eq!(Stage::Ready.fraction(), 1.0);
        assert!(
            (Stage::Downloading {
                downloaded: 50,
                total: 100
            }
            .fraction()
                - 0.5)
                .abs()
                < 1e-6
        );
        assert_eq!(
            Stage::Downloading {
                downloaded: 1,
                total: 0
            }
            .fraction(),
            0.0
        );
        assert_eq!(
            Stage::Downloading {
                downloaded: 300,
                total: 100
            }
            .fraction(),
            1.0
        );
    }

    /// Exercises the exact path the app uses, but with the already-cached jar so
    /// no network is needed. Skips when the cache is empty.
    #[test]
    fn the_loader_bakes_a_cached_jar_and_reports_ready() {
        let cache = rscraft_assets::default_cache_dir();
        if !cache.join("1.8.9").join("client.jar").is_file() {
            eprintln!("skipping: no cached 1.8.9 client.jar");
            return;
        }
        let loader = Loader::start(cache);
        let mut result = None;
        for _ in 0..400 {
            if let Some(r) = loader.poll() {
                result = Some(r);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let textures = result
            .expect("the loader finished")
            .expect("textures baked");
        assert!(!textures.is_fallback());
        assert_eq!(loader.stage(), Stage::Ready);
        assert!(
            textures
                .layers(rscraft_world::Block::GRASS, crate::mesh::Face::NegX)
                .is_some(),
            "grass side has a texture"
        );
    }

    #[test]
    fn a_panicking_loader_becomes_a_failure_instead_of_hanging() {
        let dir = std::env::temp_dir().join(format!("rscraft-loader-panic-{}", std::process::id()));
        let loader = Loader::start_with(dir, |_, _| panic!("boom"));
        let mut result = None;
        for _ in 0..400 {
            if let Some(r) = loader.poll() {
                result = Some(r);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let result = result.expect("a panicking load still reports a result");
        assert!(result.is_err());
        assert!(matches!(loader.stage(), Stage::Failed(_)));
    }
}
