import { motion } from 'framer-motion';
import { CheckCircle2, FileUp, Laptop, Smartphone, Wifi } from 'lucide-react';
import { useState } from 'react';

const STEPS = [
  {
    num: 'STEP 01',
    title: 'Open RustLink',
    desc: 'Launch the portable Windows app (no admin) and the 45.5 KB Android app — or toggle Browser Share for any phone camera without installing an app.',
    icon: Wifi,
    tags: ['Windows x64', 'Android 10+'],
  },
  {
    num: 'STEP 02',
    title: 'Pair in 1 Second',
    desc: 'Auto-discover your PC on Wi-Fi with unified RLD1? discovery, scan the QR code, or paste the 32-character pairing code.',
    icon: FileUp,
    tags: ['UDP 45318', 'TLS 45319', 'TCP 45317'],
  },
  {
    num: 'STEP 03',
    title: 'Drop & Blast',
    desc: 'Drop multi-file selections or nested folders. Confirm once per batch when auto-accept is off and watch green verified checkmarks lock in.',
    icon: CheckCircle2,
    tags: ['4× Striped', 'KeepBoth Safe', 'BLAKE3 OK'],
  },
];

export function HowItWorks() {
  const [active, setActive] = useState(0);

  return (
    <section id="how-it-works" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 0.25 }}
          transition={{ duration: 0.5 }}
          className="mx-auto max-w-2xl text-center"
        >
          <span className="text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
            How it works
          </span>
          <h2 className="mt-3 text-3xl sm:text-5xl font-bold tracking-tight text-white">
            Three steps. <span className="text-gradient-purple">Zero friction.</span>
          </h2>
        </motion.div>

        {/* Animated Laptop -> Smartphone File Transfer Visual */}
        <div className="mx-auto mt-12 max-w-2xl rounded-3xl border border-white/10 bg-[#100e1c]/80 p-6 sm:p-8 backdrop-blur-xl">
          <div className="relative flex items-center justify-between">
            <div className="relative z-10 flex flex-col items-center gap-2">
              <div className="flex h-16 w-16 items-center justify-center rounded-2xl border border-[#8855FF]/40 bg-[#1a1533] text-[#c4b5fd] shadow-[0_0_28px_rgba(136,85,255,0.28)]">
                <Laptop className="h-7 w-7" />
              </div>
              <span className="text-xs font-semibold text-white">Windows PC</span>
            </div>

            <div className="relative flex-1 px-2">
              <svg viewBox="0 0 500 110" className="h-24 w-full overflow-visible" aria-hidden="true">
                <defs>
                  <linearGradient id="hiwGrad" x1="0" y1="0" x2="1" y2="0">
                    <stop offset="0%" stopColor="#8855FF" stopOpacity="0.3" />
                    <stop offset="50%" stopColor="#a78bfa" stopOpacity="1" />
                    <stop offset="100%" stopColor="#22c55e" stopOpacity="0.7" />
                  </linearGradient>
                </defs>
                <path
                  d="M 20 82 C 150 12, 350 12, 480 82"
                  fill="none"
                  stroke="url(#hiwGrad)"
                  strokeWidth="2.5"
                  strokeDasharray="8 8"
                  className="animate-dash"
                />
                <circle r="7" fill="#c4b5fd">
                  <animateMotion
                    dur="2.4s"
                    repeatCount="indefinite"
                    path="M 20 82 C 150 12, 350 12, 480 82"
                  />
                </circle>
                <rect x="-12" y="-9" width="24" height="18" rx="4" fill="#8855FF" stroke="#e9d5ff" strokeWidth="1.5">
                  <animateMotion
                    dur="2.4s"
                    begin="1.2s"
                    repeatCount="indefinite"
                    path="M 20 82 C 150 12, 350 12, 480 82"
                  />
                </rect>
              </svg>
              <div className="mt-1 text-center text-[11px] font-medium text-[#22c55e]">
                Encrypted local Wi-Fi transfer · TLS 1.3 + BLAKE3
              </div>
            </div>

            <div className="relative z-10 flex flex-col items-center gap-2">
              <div className="flex h-16 w-16 items-center justify-center rounded-2xl border border-[#22c55e]/40 bg-[#121f1c] text-[#22c55e] shadow-[0_0_24px_rgba(34,197,94,0.2)]">
                <Smartphone className="h-7 w-7" />
              </div>
              <span className="text-xs font-semibold text-white">Android</span>
            </div>
          </div>
        </div>

        <div className="mt-10 grid grid-cols-1 md:grid-cols-3 gap-6">
          {STEPS.map((step, i) => {
            const Icon = step.icon;
            const isActive = active === i;
            return (
              <motion.button
                key={step.num}
                type="button"
                onClick={() => setActive(i)}
                whileHover={{ y: -4 }}
                className={`text-left rounded-2xl p-6 transition border ${
                  isActive
                    ? 'border-[#8855FF]/60 bg-[#17132c] shadow-[0_0_36px_rgba(136,85,255,0.18)]'
                    : 'border-white/[0.08] bg-[#100e1b]/80 hover:border-white/20'
                }`}
              >
                <div className="flex items-center justify-between">
                  <span className="font-mono text-xs font-bold text-[#a78bfa]">{step.num}</span>
                  <Icon className={`h-5 w-5 ${isActive ? 'text-[#22c55e]' : 'text-[#8c84ad]'}`} />
                </div>
                <h3 className="mt-4 text-lg font-bold text-white">{step.title}</h3>
                <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">{step.desc}</p>
                <div className="mt-4 flex flex-wrap gap-1.5">
                  {step.tags.map((tag) => {
                    const greenTag = tag === 'KeepBoth Safe' || tag === 'BLAKE3 OK';
                    return (
                      <span
                        key={tag}
                        className={`rounded-lg border px-2 py-0.5 font-mono text-[10px] font-semibold ${
                          greenTag
                            ? 'border-[#22c55e]/30 bg-[#22c55e]/10 text-[#86efac]'
                            : 'border-white/[0.08] bg-white/[0.04] text-[#c4b5fd]'
                        }`}
                      >
                        {tag}
                      </span>
                    );
                  })}
                </div>
              </motion.button>
            );
          })}
        </div>
      </div>
    </section>
  );
}
