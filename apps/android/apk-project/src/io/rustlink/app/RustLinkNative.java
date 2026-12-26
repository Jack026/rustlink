package io.rustlink.app;

/**
 * Explicit JNI boundary for the Rust native library (`librustlink_android.so`).
 *
 * When compiled with the Android NDK (`cargo ndk -t arm64-v8a build --release -p rustlink-android`),
 * this class loads `librustlink_android.so` and exposes verified Rust core primitives. When the NDK
 * library is absent from the APK, {@link #isLoaded()} returns {@code false} honestly rather than
 * pretending native Rust code is active.
 */
public final class RustLinkNative {
    private static final boolean LOADED;

    static {
        boolean ok = false;
        try {
            System.loadLibrary("rustlink_android");
            ok = true;
        } catch (UnsatisfiedLinkError ignored) {
            ok = false;
        }
        LOADED = ok;
    }

    private RustLinkNative() {}

    public static boolean isLoaded() {
        return LOADED;
    }

    public static String statusLabel() {
        return LOADED
                ? "Native Rust core active (librustlink_android.so)"
                : "Protocol v1.0 Java glue active (NDK .so not bundled)";
    }
}
