import { AnimatePresence, motion } from 'framer-motion';
import { ChevronDown } from 'lucide-react';
import { useState } from 'react';
import { SITE_CONFIG } from '../config/site';

const FAQS = [
  {
    q: 'Is RustLink free?',
    a: 'Yes. RustLink is completely free to download and use on Windows and Android with no mandatory subscription, payment wall, ads, or user account required.',
  },
  {
    q: 'Is RustLink open source?',
    a: `Yes. The entire workspace is published on GitHub (${SITE_CONFIG.repoUrl}) under ${SITE_CONFIG.license}. Anyone can inspect the code, verify release hashes, or contribute improvements.`,
  },
  {
    q: 'How do I connect Windows and Android?',
    a: 'Put both devices on the same Wi-Fi network or mobile hotspot and open RustLink. Pair using automatic Wi-Fi discovery, the QR code, Copy Link / Paste Link, or the 32-character manual code. If you prefer not to install the Android app, toggle Browser Share on Windows (off by default).',
  },
  {
    q: 'Where can I download the latest version?',
    a: `Official builds for Windows (portable & installer), Android APK, and the CLI are published on GitHub Releases (${SITE_CONFIG.releasesUrl}).`,
  },
  {
    q: 'How can I report a bug?',
    a: `Open an issue on GitHub Issues (${SITE_CONFIG.issuesUrl}). You can also export a privacy-safe redacted diagnostics report directly from RustLink Settings on Windows.`,
  },
  {
    q: 'How can I support development?',
    a: 'Starring the repo, sharing RustLink with friends, reporting bugs, or buying an optional coffee on Buy Me a Coffee all help keep independent development going — and RustLink stays free either way.',
  },
];

export function FaqSection() {
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <section id="faq" className="relative py-24 sm:py-28">
      <div className="mx-auto max-w-3xl px-4 sm:px-6 lg:px-8">
        <div className="text-center">
          <span className="text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
            FAQ
          </span>
          <h2 className="mt-3 text-3xl sm:text-4xl font-bold tracking-tight text-white">
            Frequently asked questions
          </h2>
        </div>

        <div className="mt-10 space-y-3">
          {FAQS.map((item, idx) => {
            const open = openIdx === idx;
            return (
              <div
                key={item.q}
                className="overflow-hidden rounded-2xl border border-white/[0.08] bg-[#100e1b]/80"
              >
                <button
                  type="button"
                  onClick={() => setOpenIdx(open ? null : idx)}
                  aria-expanded={open}
                  className="flex w-full items-center justify-between gap-4 px-5 py-4 text-left text-sm sm:text-base font-semibold text-white transition hover:bg-white/[0.03]"
                >
                  <span>{item.q}</span>
                  <ChevronDown
                    className={`h-4 w-4 shrink-0 text-[#a78bfa] transition-transform duration-200 ${
                      open ? 'rotate-180' : ''
                    }`}
                  />
                </button>
                <AnimatePresence initial={false}>
                  {open && (
                    <motion.div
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
