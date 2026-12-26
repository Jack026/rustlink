import { motion } from 'framer-motion';
import { Code2, Feather, Layers, Repeat, Smartphone, Users } from 'lucide-react';
import { TiltCard } from './TiltCard';

const FEATURES = [
  {
    num: '01',
    title: 'Cross-device sharing',
    desc: 'Move files and nested folders between Windows PCs and Android devices over your local Wi-Fi or hotspot.',
    icon: Repeat,
    badge: 'Windows ↔ Android',
  },
  {
    num: '02',
    title: 'Simple transfers',
    desc: 'Drag and drop files, confirm once per batch, and track clear progress without repeated popups or clutter.',
    icon: Layers,
    badge: 'Batch queues',
  },
  {
    num: '03',
    title: 'Lightweight experience',
    desc: 'Native Windows app built in Rust using ~20.1 MB idle RAM, alongside a tiny 45.5 KB signed Android APK.',
    icon: Feather,
    badge: 'Built in Rust',
  },
  {
    num: '04',
    title: 'Open source',
    desc: 'Inspect every line of code, verify SHA-256 release checksums, report issues, and contribute on GitHub.',
    icon: Code2,
    badge: 'MIT / Apache-2.0',
  },
  {
    num: '05',
    title: 'Modern interface',
    desc: 'Obsidian-violet dark UI (plus light theme on Windows) crafted cleanly for desktop mice and mobile touch.',
    icon: Smartphone,
    badge: 'Desktop & Mobile',
  },
  {
    num: '06',
    title: 'Community powered',
    desc: 'Free to download and use with no mandatory accounts, subscriptions, ads, or analytics tracking.',
    icon: Users,
    badge: 'Free forever',
  },
];

export function FeaturesSection() {
  return (
    <section id="features" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 0.25 }}
          transition={{ duration: 0.5 }}
          className="mx-auto max-w-2xl text-center"
        >
          <span className="text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
            Core Capabilities
          </span>
          <h2 className="mt-3 text-3xl sm:text-5xl font-bold tracking-tight text-white">
            Designed to feel <span className="text-gradient-purple">effortless.</span>
          </h2>
          <p className="mt-4 text-base text-[#a8a1c7]">
            Built around real everyday file sharing between Windows and Android — focused on speed,
            simplicity, and transparency.
          </p>
        </motion.div>

        <div className="mt-14 grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
          {FEATURES.map((f, idx) => {
            const Icon = f.icon;
            return (
              <motion.div
                key={f.num}
                initial={{ opacity: 0, y: 24 }}
                whileInView={{ opacity: 1, y: 0 }}
                viewport={{ once: true, amount: 0.2 }}
                transition={{ duration: 0.45, delay: idx * 0.06 }}
              >
                <TiltCard className="h-full p-6">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-xs font-semibold text-[#a78bfa]">{f.num}</span>
                    <span className="rounded-full border border-white/10 bg-white/5 px-2.5 py-0.5 text-[11px] font-medium text-[#c4b5fd]">
                      {f.badge}
                    </span>
                  </div>
                  <div className="mt-5 inline-flex h-12 w-12 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd] transition-transform duration-300 group-hover:scale-110">
                    <Icon className="h-5 w-5" />
                  </div>
                  <h3 className="mt-5 text-lg font-bold text-white">{f.title}</h3>
                  <p className="mt-2 text-sm leading-relaxed text-[#a8a1c7]">{f.desc}</p>
                </TiltCard>
              </motion.div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
