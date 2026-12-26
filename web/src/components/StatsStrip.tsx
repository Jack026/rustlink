import { motion, useInView, useReducedMotion } from 'framer-motion';
import { ExternalLink, Gauge } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { SITE_CONFIG } from '../config/site';
import { HERO_STATS, type HeroStat } from '../data/siteContent';

function AnimatedStatValue({ stat, active }: { stat: HeroStat; active: boolean }) {
  const prefersReduced = useReducedMotion();
  const [display, setDisplay] = useState(prefersReduced ? stat.value : 0);

  useEffect(() => {
    if (prefersReduced) {
      setDisplay(stat.value);
      return;
    }
    if (!active) return;

    let rafId = 0;
    const duration = 900;
    const start = performance.now();

    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      // Cubic ease-out for crisp deceleration
      const eased = 1 - Math.pow(1 - t, 3);
      setDisplay(stat.value * eased);
      if (t < 1) {
        rafId = requestAnimationFrame(tick);
      } else {
        setDisplay(stat.value);
      }
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [active, prefersReduced, stat.value]);

  const formatted = display.toLocaleString('en-US', {
    minimumFractionDigits: stat.decimals,
    maximumFractionDigits: stat.decimals,
  });

  const accentClass =
    stat.accent === 'green'
      ? 'text-[#86efac]'
      : stat.accent === 'electric'
        ? 'text-[#c4b5fd]'
        : 'text-white';

  return (
    <div className="flex items-baseline gap-1.5 font-mono tabular-nums">
      <span className={`text-3xl sm:text-[2.15rem] font-extrabold tracking-tight ${accentClass}`}>
        {stat.prefix ?? ''}
        {formatted}
      </span>
      <span className="text-xs sm:text-sm font-semibold text-[#a78bfa]">{stat.unit}</span>
    </div>
  );
}

export function StatsStrip() {
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInView(ref, { once: true, amount: 0.05 });

  return (
    <section className="relative py-8 sm:py-12" aria-label="Verified v0.6.0 benchmarks">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          ref={ref}
          initial={{ opacity: 0, y: 18 }}
          animate={inView ? { opacity: 1, y: 0 } : undefined}
          transition={{ duration: 0.5 }}
          className="glass-card overflow-hidden rounded-3xl border-white/[0.09] p-2"
        >
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2">
            {HERO_STATS.map((stat) => (
              <div
                key={stat.label}
                className="flex flex-col justify-between rounded-2xl border border-white/[0.05] bg-[#0c0a15]/70 px-5 py-5 transition-colors hover:border-[#8855FF]/35 hover:bg-[#120f21]/80"
              >
                <AnimatedStatValue stat={stat} active={inView} />
                <p className="mt-2 text-xs leading-relaxed text-[#a8a1c7]">{stat.label}</p>
              </div>
            ))}
          </div>
        </motion.div>

        <p className="mt-3.5 flex flex-wrap items-center justify-center gap-x-2 gap-y-1 text-center text-xs text-[#8f88b0]">
          <Gauge className="h-3.5 w-3.5 shrink-0 text-[#a78bfa]" aria-hidden="true" />
          <span>
            Loopback measurements on Ryzen 7 6800H / Windows 11 with incompressible payloads;
            physical Wi-Fi speed depends on your router and device.
          </span>
          <a
            href={SITE_CONFIG.benchmarksUrl}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 font-medium text-[#c4b5fd] underline decoration-[#8855FF]/60 underline-offset-2 hover:text-white"
          >
            Full methodology in BENCHMARKS.md
            <ExternalLink className="h-3 w-3" aria-hidden="true" />
          </a>
        </p>
      </div>
    </section>
  );
}
