//! The `cdylib` entry point Android's `NativeActivity` calls.
//!
//! `android.app.lib_name` in `AndroidManifest.xml` is `rscraft_render`, so the
//! framework loads `librscraft_render.so`, runs `ANativeActivity_onCreate` from
//! the `android-activity` crate (pulled in by winit's `android-native-activity`
//! feature), and that in turn calls the `android_main` below.

use winit::platform::android::activity::AndroidApp;

/// Android's real entry point. Kept separate from `app::run` so the desktop
/// `main` and the Android `NativeActivity` share one frame loop.
///
/// `app` must be passed on: unlike every other platform, Android does not make
/// the activity global state, and `EventLoop::new()` panics without it.
#[allow(unsafe_code)] // `#[unsafe(no_mangle)]` is the export, not unsafe code.
#[unsafe(no_mangle)]
pub fn android_main(app: AndroidApp) {
    if let Err(e) = crate::app::run_android(app) {
        log::error!("the frame loop failed: {e}");
    }
}
