import { motion } from 'framer-motion';
import { Globe, Laptop, ShieldCheck, Smartphone } from 'lucide-react';

const PLATFORMS = [
  {
    icon: Laptop,
    title: 'Windows Desktop',
    spec: 'Windows 10 / 11 · x64',
    detail: 'Portable EXE or per-user installer. No administrator rights required. Native drag-and-drop & clipboard.',
  },
  {
    icon: Smartphone,
    title: 'Android Mobile',
    spec: 'Android 10+ · API 29–34',
    detail: 'Signed APK (io.rustlink.app). No root required. Supports share sheet, folders, and saved PC pairing.',
  },
  {
    icon: Globe,
    title: 'Optional Browser Share',
    spec: 'Any local phone browser',
    detail: 'Disabled by default. Temporary 128-bit URL token with batch upload and streaming ZIP/ZIP64 Download All.',
  },
  {
    icon: ShieldCheck,
    title: 'Local Verification',
    spec: 'TLS 1.3 · BLAKE3 · KeepBoth',
    detail: 'Mutual auth on PC-to-PC, SHA-256 cert pinning on Android RLP2/RLP3, and safe non-overwriting file saves.',
  },
];

export function CompatibilitySection() {
  return (
    <section className="relative py-16 sm:py-24">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-5">
          {PLATFORMS.map((p, idx) => {
            const Icon = p.icon;
            return (
              <motion.div
                key={p.title}
                initial={{ opacity: 0, y: 18 }}
                whileInView={{ opacity: 1, y: 0 }}
                viewport={{ once: true, amount: 0.2 }}
                transition={{ duration: 0.4, delay: idx * 0.05 }}
                className="rounded-2xl border border-white/[0.08] bg-[#100e1b]/75 p-5"
              >
                <div className="inline-flex h-10 w-10 items-center justify-center rounded-xl bg-white/5 text-[#c4b5fd]">
                  <Icon className="h-5 w-5" />
                </div>
                <h3 className="mt-4 text-base font-bold text-white">{p.title}</h3>
                <div className="mt-1 font-mono text-xs text-[#22c55e]">{p.spec}</div>
                <p className="mt-2.5 text-xs leading-relaxed text-[#a8a1c7]">{p.detail}</p>
              </motion.div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
