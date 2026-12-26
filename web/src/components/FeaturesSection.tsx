import { motion } from 'framer-motion';
import {
  Check,
  ClipboardCheck,
  FolderOpen,
  QrCode,
  ShieldCheck,
  WifiOff,
  Zap,
} from 'lucide-react';
import { TiltCard } from './TiltCard';

const STRIPED_LANES = [
  { id: 'Lane 01', tag: 'TLS 1.3', width: '92%', delay: '0s' },
  { id: 'Lane 02', tag: 'TLS 1.3', width: '86%', delay: '0.28s' },
  { id: 'Lane 03', tag: 'TLS 1.3', width: '96%', delay: '0.52s' },
  { id: 'Lane 04', tag: 'BLAKE3', width: '89%', delay: '0.78s', green: true },
];

const OFFLINE_CHECKS = [
  'Zero cloud uploads',
  'Zero sign-in walls',
  'Zero tracking pixels',
  'Works on airplane hotspot',
];

export function FeaturesSection() {
  return (
    <section id="features" aria-labelledby="features-title" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 'some' }}
          transition={{ duration: 0.5 }}
          className="max-w-2xl"
        >
          <span className="text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
            Engineered in Rust
          </span>
          <h2
            id="features-title"
            className="mt-3 text-3xl sm:text-5xl font-bold tracking-tight text-white"
          >
            Built for <span className="text-gradient-purple">speed, privacy,</span> and everyday
            flow.
          </h2>
          <p className="mt-4 text-base text-[#a8a1c7]">
            Every transfer runs directly across your local network with strict security invariants
            and a tiny native footprint.
          </p>
        </motion.div>

        <div className="mt-12 grid grid-cols-1 md:grid-cols-2 lg:grid-cols-12 gap-5">
          {/* Card 1 (wide 7 cols): Multi-Stream Engine */}
          <motion.div
            initial={{ opacity: 0, y: 22 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.45 }}
            className="md:col-span-2 lg:col-span-7"
          >
            <TiltCard className="h-full p-6 sm:p-7">
              <div className="flex items-center justify-between gap-3">
                <div className="inline-flex h-11 w-11 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                  <Zap className="h-5 w-5" aria-hidden="true" />
                </div>
                <span className="rounded-full border border-[#8855FF]/40 bg-[#8855FF]/15 px-3 py-1 font-mono text-[11px] font-semibold text-[#d8cbff]">
                  4× Striped
                </span>
              </div>

              <h3 className="mt-5 text-xl font-bold text-white">Blazing Fast Multi-Stream Engine</h3>
              <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">
                Parallel 4-stream{' '}
                <span className="font-mono text-[#d8cbff]">TCP+TLS 1.3</span> striping saturates
                modern CPUs and NVMe drives, backed by a tuned{' '}
                <span className="font-mono text-[#d8cbff]">QUIC Cubic</span> fallback at{' '}
                <span className="font-mono text-white tabular-nums">192.0 MiB/s</span> and adaptive{' '}
                <span className="font-mono text-[#d8cbff]">Zstd</span> compression for compressible
                assets.
              </p>

              {/* Animated 4-Lane Schematic */}
              <div
                aria-hidden="true"
                className="mt-6 space-y-2.5 rounded-2xl border border-white/[0.07] bg-[#0a0812]/80 p-4"
              >
                {STRIPED_LANES.map((lane) => (
                  <div key={lane.id} className="grid grid-cols-[58px_1fr_58px] items-center gap-3">
                    <span className="font-mono text-[11px] text-[#9e96bf]">{lane.id}</span>
                    <div className="h-2.5 overflow-hidden rounded-full bg-white/[0.06]">
                      <div
                        className={`animate-lane h-full rounded-full ${
                          lane.green
                            ? 'bg-gradient-to-r from-[#16a34a] to-[#4ade80]'
                            : 'bg-gradient-to-r from-[#6d4aff] via-[#8855FF] to-[#c4b5fd]'
                        }`}
                        style={{ width: lane.width, animationDelay: lane.delay }}
                      />
                    </div>
                    <span
                      className={`text-right font-mono text-[11px] font-semibold ${
                        lane.green ? 'text-[#86efac]' : 'text-[#c4b5fd]'
                      }`}
                    >
                      {lane.tag}
                    </span>
                  </div>
                ))}
              </div>
            </TiltCard>
          </motion.div>

          {/* Card 2 (5 cols): 100% Offline */}
          <motion.div
            initial={{ opacity: 0, y: 22 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.45, delay: 0.06 }}
            className="md:col-span-2 lg:col-span-5"
          >
            <TiltCard className="h-full p-6 sm:p-7 flex flex-col">
              <div className="flex items-center justify-between gap-3">
                <div className="inline-flex h-11 w-11 items-center justify-center rounded-xl border border-[#22c55e]/30 bg-[#22c55e]/12 text-[#86efac]">
                  <WifiOff className="h-5 w-5" aria-hidden="true" />
                </div>
                <span className="inline-flex items-center gap-1.5 rounded-full border border-[#22c55e]/35 bg-[#22c55e]/12 px-3 py-1 text-[11px] font-semibold text-[#86efac]">
                  <span className="h-1.5 w-1.5 rounded-full bg-[#22c55e]" />
                  Local Only
                </span>
              </div>

              <h3 className="mt-5 text-xl font-bold text-white">100% Offline &amp; Local-Only</h3>
              <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">
                Transfers never leave your room. No cloud relay, no internet connection required, no
                accounts, no ads, and zero telemetry ever phone home.
              </p>

              <ul
                aria-label="Offline guarantees"
                className="mt-6 grid grid-cols-1 sm:grid-cols-2 gap-2.5 pt-2"
              >
                {OFFLINE_CHECKS.map((item) => (
                  <li
                    key={item}
                    className="flex items-center gap-2 rounded-xl border border-white/[0.07] bg-[#0a0812]/75 px-3 py-2.5 text-xs font-medium text-[#d8d3eb]"
                  >
                    <Check className="h-3.5 w-3.5 shrink-0 text-[#22c55e]" aria-hidden="true" />
                    {item}
                  </li>
                ))}
              </ul>
            </TiltCard>
          </motion.div>

          {/* Card 3 (4 cols): End-to-End TLS 1.3 + BLAKE3 */}
          <motion.div
            initial={{ opacity: 0, y: 22 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.45, delay: 0.1 }}
            className="lg:col-span-4"
          >
            <TiltCard className="h-full p-6">
              <div className="inline-flex h-11 w-11 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                <ShieldCheck className="h-5 w-5" aria-hidden="true" />
              </div>
              <h3 className="mt-5 text-lg font-bold text-white">End-to-End TLS 1.3 + BLAKE3</h3>
              <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">
                Pinned <span className="font-mono text-[#d8cbff]">Ed25519 / P-256</span>{' '}
                identities, Windows <span className="font-mono text-[#d8cbff]">DPAPI</span> key
                storage, streaming <span className="font-mono text-[#86efac]">BLAKE3</span>{' '}
                verification, and atomic non-overwriting{' '}
                <span className="font-mono text-[#d8cbff]">KeepBoth</span> conflict safety.
              </p>
            </TiltCard>
          </motion.div>

          {/* Card 4 (4 cols): Multi-File & Nested Folders */}
          <motion.div
            initial={{ opacity: 0, y: 22 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.45, delay: 0.14 }}
            className="lg:col-span-4"
          >
            <TiltCard className="h-full p-6">
              <div className="inline-flex h-11 w-11 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                <FolderOpen className="h-5 w-5" aria-hidden="true" />
              </div>
              <h3 className="mt-5 text-lg font-bold text-white">Multi-File &amp; Nested Folders</h3>
              <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">
                Queue dozens of files and deep directory trees via drag-and-drop. Receivers approve
                once per batch with count and total size upfront, plus per-item progress, cancel,
                and retry.
              </p>
            </TiltCard>
          </motion.div>

          {/* Card 5 (4 cols): Zero-Install Browser Share */}
          <motion.div
            initial={{ opacity: 0, y: 22 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.45, delay: 0.18 }}
            className="md:col-span-2 lg:col-span-4"
          >
            <TiltCard className="h-full p-6">
              <div className="inline-flex h-11 w-11 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                <QrCode className="h-5 w-5" aria-hidden="true" />
              </div>
              <h3 className="mt-5 text-lg font-bold text-white">Zero-Install Browser Share</h3>
              <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">
                Off by default. Toggle on to serve a temporary 128-bit token URL on your local Wi-Fi
                — any phone camera can upload batches or stream{' '}
                <span className="font-mono text-[#d8cbff]">PKZIP/ZIP64</span> downloads with no app
                install.
              </p>
            </TiltCard>
          </motion.div>

          {/* Card 6 (12 cols): Bidirectional Clipboard Sync */}
          <motion.div
            initial={{ opacity: 0, y: 22 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.45, delay: 0.22 }}
            className="md:col-span-2 lg:col-span-12"
          >
            <TiltCard className="p-6 sm:p-7">
              <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-center">
                <div className="lg:col-span-6">
                  <div className="flex items-center gap-3">
                    <div className="inline-flex h-11 w-11 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                      <ClipboardCheck className="h-5 w-5" aria-hidden="true" />
                    </div>
                    <span className="rounded-full border border-[#8855FF]/35 bg-[#8855FF]/15 px-3 py-1 font-mono text-[11px] font-semibold text-[#d8cbff]">
                      PC ↔ Phone
                    </span>
                  </div>
                  <h3 className="mt-4 text-xl font-bold text-white">Bidirectional Clipboard Sync</h3>
                  <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">
                    Copy a link, code snippet, or Unicode note on Windows and paste instantly on
                    Android — or the reverse. Built-in origin deduplication stops echo loops, while
                    best-effort heuristics help safeguard OTPs and passwords.
                  </p>
                </div>

                <div
                  aria-hidden="true"
                  className="lg:col-span-6 grid grid-cols-1 sm:grid-cols-[1fr_auto_1fr] items-center gap-3 rounded-2xl border border-white/[0.07] bg-[#0a0812]/80 p-4"
                >
                  <div className="rounded-xl border border-white/[0.08] bg-[#141124] px-4 py-3 text-center sm:text-left">
                    <div className="font-mono text-xs font-bold tracking-wider text-white">
                      WINDOWS
                    </div>
                    <div className="mt-1 text-[11px] text-[#9e96bf]">Origin ID · Dedup window</div>
                  </div>
                  <div className="flex items-center justify-center">
                    <span className="inline-flex items-center rounded-full border border-[#22c55e]/35 bg-[#22c55e]/12 px-3 py-1 font-mono text-[11px] font-semibold text-[#86efac]">
                      ⇄ TLS 1.3
                    </span>
                  </div>
                  <div className="rounded-xl border border-white/[0.08] bg-[#141124] px-4 py-3 text-center sm:text-right">
                    <div className="font-mono text-xs font-bold tracking-wider text-white">
                      ANDROID
                    </div>
                    <div className="mt-1 text-[11px] text-[#9e96bf]">
                      Unicode · URLs · OTP guard
                    </div>
                  </div>
                </div>
              </div>
            </TiltCard>
          </motion.div>
        </div>
      </div>
    </section>
  );
}
