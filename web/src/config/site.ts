/**
 * Central RustLink website configuration.
 * Update URLs or flip `useDirectAssetLinks` to `true` once you publish the matching
 * GitHub Release tag (e.g. `v0.6.0`) with the 4 binaries attached.
 */
export const SITE_CONFIG = {
  brand: 'RustLink',
  tagline: 'Blazing fast. Zero-trust secure.',
  version: 'v0.6.0',
  releaseTag: 'v0.6.0',
  license: 'MIT OR Apache-2.0',

  // Real configured external links
  repoUrl: 'https://github.com/Jack026/rustlink',
  releasesUrl: 'https://github.com/Jack026/rustlink/releases/latest',
  issuesUrl: 'https://github.com/Jack026/rustlink/issues',
  discussionsUrl: 'https://github.com/Jack026/rustlink/discussions',
  benchmarksUrl: 'https://github.com/Jack026/rustlink/blob/main/BENCHMARKS.md',
  securityUrl: 'https://github.com/Jack026/rustlink/blob/main/SECURITY.md',
  knownLimitationsUrl: 'https://github.com/Jack026/rustlink/blob/main/KNOWN_LIMITATIONS.md',
  advisoriesUrl: 'https://github.com/Jack026/rustlink/security/advisories/new',
  buyMeACoffeeUrl: 'https://buymeacoffee.com/SouravJSDev',
  contactEmail: 'souravjyotisahariah@gmail.com',

  /**
   * Keep `false` until the v0.6.0 release assets are uploaded to GitHub Releases so every
   * download button opens the live Releases page instead of hitting a 404.
   * Set to `true` after uploading all 4 assets to tag `v0.6.0`.
   */
  useDirectAssetLinks: false,

  assets: {
    windowsPortable: {
      id: 'windows-portable',
      label: 'Windows Portable',
      filename: 'rustlink-windows.exe',
      size: '5.47 MB',
      bytes: '5,469,184 bytes',
      platform: 'Windows 10 / 11 (x64)',
      notes: 'No install or administrator privileges required. ~20.1 MB idle RAM.',
      sha256: '95016b8e5e755e7a40a58e29c0ef2230940877112914b544bcdfd4a79e36c8dd',
    },
    windowsInstaller: {
      id: 'windows-installer',
      label: 'Windows Installer',
      filename: 'rustlink-windows-installer.exe',
      size: '3.99 MB',
      bytes: '3,989,504 bytes',
      platform: 'Windows 10 / 11 (x64)',
      notes: 'Per-user installer bundling GUI, CLI, and install/uninstall scripts.',
      sha256: 'f22abae6d9b1b644da6516b062c5651192d182fbfae0129176b035f1f772334d',
    },
    androidApk: {
      id: 'android-apk',
      label: 'Android APK',
      filename: 'rustlink-android.apk',
      size: '45.5 KB',
      bytes: '45,533 bytes',
      platform: 'Android 10+ (API 29–34)',
      notes: 'Signed APK (io.rustlink.app v0.6.0, versionCode 7). No root required.',
      sha256: '0eadd3836f54e36b3a4bbacc72122294a59471623304aa39f5d6f63908be198e',
    },
    cli: {
      id: 'cli',
      label: 'RustLink CLI',
      filename: 'rustlink-cli.exe',
      size: '5.47 MB',
      bytes: '5,469,184 bytes',
      platform: 'Windows (x64)',
      notes: 'Multi-file & nested folder batching, discovery, QR, and loopback benchmarks.',
      sha256: 'a80bc6747bd5a568d5c96bf6fffa51510564a10106daf176d72913bc07378577',
    },
  },
} as const;

export function getAssetDownloadUrl(filename: string): string {
  if (SITE_CONFIG.useDirectAssetLinks) {
    return `${SITE_CONFIG.repoUrl}/releases/download/${SITE_CONFIG.releaseTag}/${filename}`;
  }
  return SITE_CONFIG.releasesUrl;
}
