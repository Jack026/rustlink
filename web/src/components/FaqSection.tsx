import { AnimatePresence, motion } from 'framer-motion';
import { ChevronDown } from 'lucide-react';
import { useState } from 'react';
import { SITE_CONFIG } from '../config/site';

const FAQS = [
  {
    q: 'Does RustLink need an internet connection?',
    a: 'No. RustLink works 100% offline over your local Wi-Fi router, mobile hotspot, Ethernet, or USB tethering. Nothing is ever uploaded to a cloud server, and there is no account or sign-in step.',
  },
  {
    q: 'Why aren’t there competitor benchmark bars?',
    a: 'Because honest benchmarks only plot numbers measured under the same reproducible conditions. Until head-to-head physical Wi-Fi tests are run against other tools (AirDrop, Quick Share, LocalSend, KDE Connect, Syncthing), RustLink only publishes its own verified loopback progression and lets you rerun it yourself via rustlink-cli.exe bench-loopback --mb 256.',
  },
  {
    q: 'Are my files encrypted in transit?',
    a: 'Yes. Native transfers use TLS 1.3 (AES-128-GCM) with end-to-end BLAKE3 integrity verification: PC-to-PC (:45317) uses mutual authentication, and Windows ↔ Android RLP2/RLP3 (:45319) enforces SHA-256 certificate pinning with Windows DPAPI key storage. Optional Browser Share (:45320, OFF by default) is a scoped local HTTP mode protected by a 128-bit CSPRNG token and 15-minute TTL — use the Android app on untrusted Wi-Fi.',
  },
  {
    q: 'Will RustLink overwrite existing files?',
    a: 'Never silently. RustLink writes atomically and defaults to non-overwriting KeepBoth conflict handling so existing files stay intact, and incoming batches require explicit user approval when Auto-accept is off (the default).',
  },
  {
    q: 'How do I share without installing an Android app?',
    a: 'Click Use Phone Camera (No App) in the Windows app to enable optional Browser Share (off by default). Scan the QR code with any Android or iPhone camera to upload batches or tap Download All for streaming PKZIP/ZIP64 downloads over a temporary 128-bit local token URL.',
  },
  {
    q: 'Is RustLink free and open source forever?',
    a: `Yes. RustLink is dual-licensed under ${SITE_CONFIG.license} with no paid tier, no file-size caps, no ads, and no telemetry. Every release binary and full source code live openly at ${SITE_CONFIG.repoUrl}.`,
  },
  {
    q: 'How can I report a bug or support development?',
    a: `Open an issue on GitHub Issues (${SITE_CONFIG.issuesUrl}) or export a privacy-safe redacted diagnostics report from Settings on Windows. Starring the repo, sharing RustLink, or buying an optional coffee on Buy Me a Coffee all help keep development going — RustLink stays free either way.`,
  },
];

export function FaqSection() {
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <section id="faq" aria-labelledby="faq-title" className="relative py-24 sm:py-28">
      <div className="mx-auto max-w-3xl px-4 sm:px-6 lg:px-8">
        <div className="text-center">
          <span className="text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
            FAQ
          </span>
          <h2
            id="faq-title"
            className="mt-3 text-3xl sm:text-4xl font-bold tracking-tight text-white"
          >
            Straight answers, zero marketing fluff
          </h2>
        </div>

        <div className="mt-10 space-y-3">
          {FAQS.map((item, idx) => {
            const open = openIdx === idx;
            const btnId = `faq-btn-${idx}`;
            const panelId = `faq-panel-${idx}`;
            return (
              <div
                key={item.q}
                className="overflow-hidden rounded-2xl border border-white/[0.08] bg-[#100e1b]/80"
              >
                <button
                  id={btnId}
                  type="button"
                  onClick={() => setOpenIdx(open ? null : idx)}
                  aria-expanded={open}
                  aria-controls={panelId}
                  className="flex w-full items-center justify-between gap-4 px-5 py-4 text-left text-sm sm:text-base font-semibold text-white transition hover:bg-white/[0.03]"
                >
                  <span>{item.q}</span>
                  <ChevronDown
                    className={`h-4 w-4 shrink-0 text-[#a78bfa] transition-transform duration-200 ${
                      open ? 'rotate-180' : ''
                    }`}
                    aria-hidden="true"
                  />
                </button>
                <AnimatePresence initial={false}>
                  {open && (
                    <motion.div
                      id={panelId}
                      role="region"
                      aria-labelledby={btnId}
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: 'auto', opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{ duration: 0.22 }}
                      className="overflow-hidden"
                    >
                      <p className="border-t border-white/[0.06] px-5 py-4 text-sm leading-relaxed text-[#a8a1c7]">
                        {item.a}
                      </p>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
