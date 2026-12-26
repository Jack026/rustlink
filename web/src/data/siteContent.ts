export type BenchmarkTone = 'muted' | 'soft' | 'primary' | 'peak' | 'green';
export type SpeedUnit = 'mib' | 'gbps';
export type BenchmarkDatasetKey = 'disk' | 'ram' | 'sizes';
export type CliSnippetKey = 'batch' | 'discover' | 'bench';

export interface HeroStat {
  value: number;
  decimals: number;
  unit: string;
  prefix?: string;
  label: string;
  accent: 'violet' | 'electric' | 'green';
}

export interface BenchmarkBar {
  id: string;
  name: string;
  valueMiB: number;
  detail?: string;
  tone: BenchmarkTone;
  badge?: string;
}

export interface BenchmarkDataset {
  key: BenchmarkDatasetKey;
  tabLabel: string;
  heading: string;
  subtitle: string;
  maxMiB: number;
  bars: BenchmarkBar[];
  reproCmd: string;
}

export interface SecurityLayer {
  num: string;
  title: string;
  description: string;
  status: 'Active' | 'Opt-In';
  highlights: string[];
}

export interface DefensePill {
  title: string;
  detail: string;
}

export interface CliLine {
  type: 'comment' | 'cmd' | 'blank';
  text?: string;
  bin?: string;
  args?: string;
}

export interface CliSnippet {
  key: CliSnippetKey;
  label: string;
  raw: string;
  lines: CliLine[];
}

/** Binary MiB/s -> decimal Gbps (1 MiB = 1,048,576 bytes = 8,388,608 bits). */
export function formatSpeed(mibPerSec: number, unit: SpeedUnit): string {
  if (unit === 'gbps') {
    const gbps = mibPerSec * 0.008388608;
    return `${gbps.toLocaleString('en-US', {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    })} Gbps`;
  }
  return `${mibPerSec.toLocaleString('en-US', {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  })} MiB/s`;
}

export const HERO_STATS: HeroStat[] = [
  {
    value: 748.5,
    decimals: 1,
    unit: 'MiB/s',
    label: '4-Stream Striped TCP+TLS 1.3 disk-to-disk peak (256 MiB loopback)',
    accent: 'violet',
  },
  {
    value: 2064.5,
    decimals: 1,
    unit: 'MiB/s',
    label: 'Multi-core TLS 1.3 AES-128-GCM RAM ceiling (128 MiB)',
    accent: 'electric',
  },
  {
    value: 20.1,
    decimals: 1,
    unit: 'MB',
    prefix: '~',
    label: 'Windows desktop app idle memory footprint (v0.6.0)',
    accent: 'green',
  },
  {
    value: 45.5,
    decimals: 1,
    unit: 'KB',
    label: 'Signed Android 10+ APK (io.rustlink.app, no root)',
    accent: 'green',
  },
];

export const BENCHMARK_DATASETS: Record<BenchmarkDatasetKey, BenchmarkDataset> = {
  disk: {
    key: 'disk',
    tabLabel: 'Disk (256 MiB)',
    heading: '256 MiB Incompressible Loopback',
    subtitle: 'Disk-to-disk · TLS 1.3 AES-128-GCM · BLAKE3 verified',
    maxMiB: 748.5,
    reproCmd: 'rustlink-cli.exe bench-loopback --mb 256',
    bars: [
      { id: 'base-quic', name: 'Earlier Baseline QUIC', valueMiB: 94.0, tone: 'muted' },
      { id: 'base-tcp', name: 'Earlier Baseline TCP+TLS 1.3', valueMiB: 146.6, tone: 'muted' },
      {
        id: 'tuned-quic',
        name: 'v0.6.0 Tuned QUIC (Cubic)',
        valueMiB: 192.0,
        badge: '2.04×',
        tone: 'soft',
      },
      {
        id: 'tcp-1s',
        name: 'v0.6.0 TCP+TLS 1.3 (1-Stream)',
        valueMiB: 737.8,
        badge: '5.03×',
        tone: 'primary',
      },
      {
        id: 'tcp-4s',
        name: 'v0.6.0 4-Stream Striped TCP+TLS 1.3',
        valueMiB: 748.5,
        badge: '5.11× PEAK',
        tone: 'peak',
      },
    ],
  },
  ram: {
    key: 'ram',
    tabLabel: 'RAM Ceilings',
    heading: '128 MiB Hardware & Crypto Ceilings',
    subtitle: 'Measured via rustlink-cli.exe bench-profile --mb 128',
    maxMiB: 2844.4,
    reproCmd: 'rustlink-cli.exe bench-profile --mb 128',
    bars: [
      { id: 'ram-quic', name: 'QUIC Cubic tuned (1-stream, RAM)', valueMiB: 155.3, tone: 'muted' },
      {
        id: 'ram-tls1',
        name: 'TCP+TLS 1.3 AES-128-GCM (1-stream, RAM)',
        valueMiB: 474.1,
        tone: 'soft',
      },
      {
        id: 'ram-tcp',
        name: 'Raw TCP Plaintext (1-stream, RAM)',
        valueMiB: 1084.7,
        tone: 'muted',
      },
      { id: 'ram-disk', name: 'Raw Disk Write (OS cache)', valueMiB: 1122.8, tone: 'primary' },
      {
        id: 'ram-tls4',
        name: 'TCP+TLS 1.3 AES-128-GCM (4-stream, RAM)',
        valueMiB: 2064.5,
        badge: '17.32 Gbps',
        tone: 'peak',
      },
      {
        id: 'ram-b3',
        name: 'Raw BLAKE3 (1-thread, RAM)',
        valueMiB: 2844.4,
        badge: '23.86 Gbps',
        tone: 'green',
      },
    ],
  },
  sizes: {
    key: 'sizes',
    tabLabel: '64 MiB & CLI',
    heading: '64 MiB & Cross-Process Transfers',
    subtitle: 'Real disk, handshake & batch measurements from BENCHMARKS.md',
    maxMiB: 507.9,
    reproCmd: 'rustlink-cli.exe bench-loopback --mb 64',
    bars: [
      {
        id: 'jvm-rlp3',
        name: '16 MiB Java JVM ↔ Rust RLP3 (sync_all)',
        valueMiB: 30.1,
        detail: '531 ms release · SHA-256 OK',
        tone: 'muted',
      },
      {
        id: 's64-quic',
        name: '64 MiB QUIC Cubic (v0.6.0)',
        valueMiB: 114.1,
        detail: 'vs 82.9 MiB/s earlier baseline',
        tone: 'soft',
      },
      {
        id: 's12-cli',
        name: '12 MiB Cross-Process CLI 4-Stream (tx)',
        valueMiB: 333.3,
        detail: '36 ms tx incl. 4× TLS handshakes',
        tone: 'primary',
      },
      {
        id: 's64-tcp1',
        name: '64 MiB TCP+TLS 1.3 1-Stream (v0.6.0)',
        valueMiB: 397.5,
        detail: 'vs 159.2 MiB/s earlier baseline',
        tone: 'primary',
      },
      {
        id: 's64-tcp4',
        name: '64 MiB TCP+TLS 1.3 4-Stream (v0.6.0)',
        valueMiB: 507.9,
        badge: '3.19× vs TCP',
        tone: 'peak',
      },
    ],
  },
};

export const BENCHMARK_ORDER: BenchmarkDatasetKey[] = ['disk', 'ram', 'sizes'];

export const SPEEDUP_HIGHLIGHTS = [
  {
    multiplier: '5.11×',
    label: '4-stream vs earlier TCP+TLS baseline',
    detail: '146.6 → 748.5 MiB/s (256 MiB)',
  },
  {
    multiplier: '2.04×',
    label: 'Tuned QUIC Cubic vs earlier QUIC',
    detail: '94.0 → 192.0 MiB/s (256 MiB)',
  },
] as const;

export const SECURITY_LAYERS: SecurityLayer[] = [
  {
    num: '01',
    title: 'TLS 1.3 & Pinned Identities',
    description:
      'Built on audited rustls, quinn, ring, and BLAKE3 — never custom crypto. Windows identity keys are wrapped with current-user DPAPI; PC-to-PC uses mutual auth (:45317) and Android RLP2/RLP3 (:45319) enforces SHA-256 certificate pinning.',
    status: 'Active',
    highlights: ['TLS 1.3 AES-128-GCM', 'Ed25519 / P-256', 'Windows DPAPI'],
  },
  {
    num: '02',
    title: 'Path Traversal & Symlink Escape Defense',
    description:
      'Rejects .. segments, leading slashes, Windows drive prefixes, UNC paths, NUL/control characters, reserved device names (CON, NUL, COM1–9), and symlinks or reparse points escaping the destination root.',
    status: 'Active',
    highlights: ['Zero Root Escape', 'Reserved Names Blocked', 'Symlink Guard'],
  },
  {
    num: '03',
    title: 'Atomic KeepBoth & Zero Auto-Execution',
    description:
      'Existing files are never silently overwritten. Auto-accept defaults to OFF so incoming batches ask once upfront, and received executables, scripts, and APKs are strictly inert data — never executed automatically.',
    status: 'Active',
    highlights: ['KeepBoth Default', 'Explicit Approval', 'Inert Payloads'],
  },
  {
    num: '04',
    title: 'Scoped Optional Browser Share',
    description:
      'Disabled by default. Toggle on to serve a temporary 128-bit CSPRNG URL token (:45320) with peer-IP binding, item/byte quotas, 15-minute TTL, and zero external scripts or fonts. Serves local HTTP — use the Android app for TLS 1.3 on shared Wi-Fi.',
    status: 'Opt-In',
    highlights: ['128-bit CSPRNG Token', '15-min TTL', 'Zero External CDNs'],
  },
];

export const DEFENSE_MATRIX_PILLS: DefensePill[] = [
  {
    title: '64-bit Replay Window',
    detail: 'Drops duplicate packets & stale 120s pairing nonces',
  },
  {
    title: 'Token-Bucket Rate Limit',
    detail: 'Per-peer DoS guard & bounded 16 MiB data frames',
  },
  {
    title: 'Zstd Bomb Guards',
    detail: 'Per-chunk output caps & expansion-ratio checks',
  },
  {
    title: 'Redacted Diagnostics',
    detail: 'Scrubs keys, tokens, nonces & clipboard payloads',
  },
];

export const CLI_SNIPPETS: Record<CliSnippetKey, CliSnippet> = {
  batch: {
    key: 'batch',
    label: 'Batch Send',
    raw: 'rustlink-cli.exe send 192.168.1.42:45317 ./photos ./report.pdf --tcp\nGet-FileHash rustlink-windows.exe -Algorithm SHA256',
    lines: [
      {
        type: 'comment',
        text: '# Send multiple files and nested folders over 4-stream TCP+TLS 1.3',
      },
      {
        type: 'cmd',
        bin: 'rustlink-cli.exe',
        args: ' send 192.168.1.42:45317 ./photos ./report.pdf --tcp',
      },
      { type: 'blank' },
      { type: 'comment', text: '# Verify release checksum on Windows PowerShell' },
      { type: 'cmd', bin: 'Get-FileHash', args: ' rustlink-windows.exe -Algorithm SHA256' },
    ],
  },
  discover: {
    key: 'discover',
    label: 'Discover',
    raw: 'rustlink-cli.exe discover\nrustlink-cli.exe serve\nrustlink-cli.exe qr',
    lines: [
      { type: 'comment', text: '# Discover nearby RustLink peers on local Wi-Fi (UDP 45318)' },
      { type: 'cmd', bin: 'rustlink-cli.exe', args: ' discover' },
      { type: 'blank' },
      { type: 'comment', text: '# Start receiver or generate a pairing QR code' },
      { type: 'cmd', bin: 'rustlink-cli.exe', args: ' serve' },
      { type: 'cmd', bin: 'rustlink-cli.exe', args: ' qr' },
    ],
  },
  bench: {
    key: 'bench',
    label: 'Benchmarks',
    raw: 'rustlink-cli.exe bench-loopback --mb 256\nrustlink-cli.exe bench-profile --mb 128',
    lines: [
      {
        type: 'comment',
        text: '# Reproduce the 256 MiB encrypted disk-to-disk loopback benchmark',
      },
      { type: 'cmd', bin: 'rustlink-cli.exe', args: ' bench-loopback --mb 256' },
      { type: 'blank' },
      { type: 'comment', text: '# Profile raw BLAKE3, disk, TCP, TLS 1.3, and QUIC ceilings' },
      { type: 'cmd', bin: 'rustlink-cli.exe', args: ' bench-profile --mb 128' },
    ],
  },
};

export const CLI_ORDER: CliSnippetKey[] = ['batch', 'discover', 'bench'];
