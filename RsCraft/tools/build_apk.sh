#!/usr/bin/env bash
# Builds an installable debug APK for arm64-v8a from rscraft-render.
#
# No Gradle: the app has no Java and no resources beyond one string, so aapt2,
# zipalign and apksigner are the whole toolchain.
#
#   tools/build_apk.sh
#
# Env: ANDROID_HOME (default ~/android-sdk), NDK_VERSION, APK_ABI.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ANDROID_HOME="${ANDROID_HOME:-$HOME/android-sdk}"
NDK_VERSION="${NDK_VERSION:-27.0.12077973}"
die() { echo "build_apk: $*" >&2; exit 1; }

ABI="${APK_ABI:-arm64-v8a}"
case "$ABI" in
  arm64-v8a) TARGET="aarch64-linux-android" ;;
  x86_64)    TARGET="x86_64-linux-android" ;;
  *) die "unsupported ABI $ABI" ;;
esac
DYN="librscraft_render.so"
LIB_NAME="rscraft_render"

API=24
BUILD_TOOLS="$ANDROID_HOME/build-tools/34.0.0"
PLATFORM="$ANDROID_HOME/platforms/android-34/android.jar"
NDK="$ANDROID_HOME/ndk/$NDK_VERSION"
OUT="$ROOT/target/apk"

for p in "$BUILD_TOOLS/aapt2" "$BUILD_TOOLS/zipalign" "$BUILD_TOOLS/apksigner" \
         "$PLATFORM" "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"; do
  [ -e "$p" ] || die "missing $p (run sdkmanager: platforms;android-34 build-tools;34.0.0 ndk;$NDK_VERSION)"
done

echo "==> compiling $ABI"
export PATH="$HOME/.cargo/bin:$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
export ANDROID_NDK_HOME="$NDK"
export ANDROID_NDK_ROOT="$NDK"
(cd "$ROOT" && cargo build --release --target "$TARGET" -p rscraft-render --lib)

SO="$ROOT/target/$TARGET/release/$DYN"
[ -f "$SO" ] || die "the cdylib was not produced: $SO"

# NativeActivity looks this symbol up; without it the app dies on launch with
# "Unable to start activity".
if command -v llvm-nm >/dev/null 2>&1 || [ -x "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm" ]; then
  NM="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm"
  "$NM" -D --defined-only "$SO" | grep -q 'ANativeActivity_onCreate' \
    || die "$DYN does not export ANativeActivity_onCreate"
  echo "==> ANativeActivity_onCreate present"
fi

echo "==> packaging"
# Only this ABI's intermediates: building another ABI must not delete the APK
# already produced for the last one.
rm -rf "$OUT/stage" "$OUT/compiled" "$OUT/unsigned.apk" "$OUT/aligned.apk"
mkdir -p "$OUT/stage/lib/$ABI" "$OUT/stage/res/values" "$OUT/compiled"
cp "$SO" "$OUT/stage/lib/$ABI/$DYN"

cat > "$OUT/stage/res/values/strings.xml" <<'XML'
<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">RsCraft</string>
</resources>
XML

cat > "$OUT/AndroidManifest.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="dev.rscraft.play"
    android:versionCode="5"
    android:versionName="0.3.0">

    <!-- Needed on first run: the 1.8.9 client jar is downloaded at runtime into
         app storage (never bundled in the APK). -->
    <uses-permission android:name="android.permission.INTERNET" />

    <uses-sdk android:minSdkVersion="$API" android:targetSdkVersion="34" />

    <!-- One or the other will be there; wgpu falls back from Vulkan to GLES. -->
    <uses-feature android:glEsVersion="0x00030000" android:required="false" />
    <uses-feature android:name="android.hardware.vulkan.version" android:required="false" />
    <uses-feature android:name="android.hardware.touchscreen" android:required="true" />

    <application
        android:label="@string/app_name"
        android:hasCode="false"
        android:debuggable="true"
        android:extractNativeLibs="true"
        android:allowBackup="false"
        android:hardwareAccelerated="true">

        <activity
            android:name="android.app.NativeActivity"
            android:label="@string/app_name"
            android:exported="true"
            android:screenOrientation="sensorLandscape"
            android:theme="@android:style/Theme.NoTitleBar.Fullscreen"
            android:configChanges="orientation|keyboard|keyboardHidden|navigation|screenSize|screenLayout|smallestScreenSize|density|uiMode|touchscreen|fontScale">

            <!-- The framework loads lib\$LIB_NAME.so and calls ANativeActivity_onCreate. -->
            <meta-data android:name="android.app.lib_name" android:value="$LIB_NAME" />

            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
XML

"$BUILD_TOOLS/aapt2" compile --dir "$OUT/stage/res" -o "$OUT/compiled/" >/dev/null
"$BUILD_TOOLS/aapt2" link \
  -o "$OUT/unsigned.apk" \
  --manifest "$OUT/AndroidManifest.xml" \
  -I "$PLATFORM" \
  --min-sdk-version "$API" \
  --target-sdk-version 34 \
  "$OUT/compiled/"*.flat

# aapt2 does not add native libraries; the APK layout is the zip path.
(cd "$OUT/stage" && zip -q -r "$OUT/unsigned.apk" "lib")

"$BUILD_TOOLS/zipalign" -f -p 4 "$OUT/unsigned.apk" "$OUT/aligned.apk" >/dev/null

KEYSTORE="${RSCRAFT_KEYSTORE:-$ROOT/target/debug.keystore}"
if [ ! -f "$KEYSTORE" ]; then
  echo "==> creating a debug keystore"
  mkdir -p "$(dirname "$KEYSTORE")"
  keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
fi

"$BUILD_TOOLS/apksigner" sign \
  --ks "$KEYSTORE" --ks-pass pass:android --key-pass pass:android \
  --ks-key-alias androiddebugkey \
  --min-sdk-version "$API" \
  --out "$OUT/rscraft-debug-$ABI.apk" "$OUT/aligned.apk"
"$BUILD_TOOLS/apksigner" verify "$OUT/rscraft-debug-$ABI.apk" >/dev/null

echo
echo "==> $OUT/rscraft-debug-$ABI.apk"
ls -lh "$OUT/rscraft-debug-$ABI.apk" | awk '{print "    size:", $5}'
echo "    install: adb install -r $OUT/rscraft-debug-$ABI.apk"
