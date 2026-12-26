import { motion, useInView, useReducedMotion } from 'framer-motion';
import { ArrowUpRight, Check, Copy, ShieldAlert, Terminal, Zap } from 'lucide-react';
import { useRef, useState, type KeyboardEvent } from 'react';
import { SITE_CONFIG } from '../config/site';
import {
  BENCHMARK_DATASETS,
  BENCHMARK_ORDER,
  formatSpeed,
  SPEEDUP_HIGHLIGHTS,
  type BenchmarkDatasetKey,
  type BenchmarkTone,
  type SpeedUnit,
} from '../data/siteContent';
import { copyToClipboard } from '../utils/clipboard';

interface SpeedSectionProps {
  onAnnounce: (msg: string) => void;
}

const BAR_FILL_CLASSES: Record<BenchmarkTone, string> = {
  muted: 'bg-white/25',
  soft: 'bg-gradient-to-r from-[#5b4b9c] to-[#8874e6]',
  primary: 'bg-gradient-to-r from-[#6d4aff] to-[#8b6bff]',
  peak: 'bar-fill-peak',
  green: 'bg-gradient-to-r from-[#16a34a] to-[#4ade80] shadow-[0_0_20px_rgba(34,197,94,0.35)]',
};

const BADGE_CLASSES: Record<BenchmarkTone, string> = {
  muted: 'border-white/10 bg-white/5 text-[#b3acd1]',
  soft: 'border-[#8855FF]/30 bg-[#8855FF]/10 text-[#c4b5fd]',
  primary: 'border-[#8855FF]/40 bg-[#8855FF]/15 text-[#ddd6fe]',
  peak: 'border-[#a78bfa]/55 bg-[#8855FF]/25 text-white shadow-[0_0_12px_rgba(136,85,255,0.28)]',
  green: 'border-[#22c55e]/40 bg-[#22c55e]/15 text-[#86efac]',
};

export function SpeedSection({ onAnnounce }: SpeedSectionProps) {
  const [datasetKey, setDatasetKey] = useState<BenchmarkDatasetKey>('disk');
  const [unit, setUnit] = useState<SpeedUnit>('mib');
  const [copiedCmd, setCopiedCmd] = useState(false);

  const chartRef = useRef<HTMLDivElement>(null);
  const inView = useInView(chartRef, { once: true, amount: 0.05 });
  const prefersReduced = useReducedMotion();

  const dataset = BENCHMARK_DATASETS[datasetKey];

  const handleTabKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const idx = BENCHMARK_ORDER.indexOf(datasetKey);
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      setDatasetKey(BENCHMARK_ORDER[(idx + 1) % BENCHMARK_ORDER.length]);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      setDatasetKey(BENCHMARK_ORDER[(idx - 1 + BENCHMARK_ORDER.length) % BENCHMARK_ORDER.length]);
    } else if (e.key === 'Home') {
      e.preventDefault();
      setDatasetKey(BENCHMARK_ORDER[0]);
    } else if (e.key === 'End') {
      e.preventDefault();
      setDatasetKey(BENCHMARK_ORDER[BENCHMARK_ORDER.length - 1]);
    }
  };

  const handleCopyCmd = async () => {
    const ok = await copyToClipboard(dataset.reproCmd);
    if (ok) {
      setCopiedCmd(true);
      onAnnounce(`Copied benchmark command: ${dataset.reproCmd}`);
      window.setTimeout(() => setCopiedCmd(false), 2000);
    } else {
      onAnnounce('Clipboard unavailable — please copy the command manually');
    }
  };

  return (
    <section
      id="speed"
      aria-labelledby="speed-title"
      className="relative border-y border-white/[0.06] bg-gradient-to-b from-[#0e0c1a]/50 via-[#120f20]/70 to-[#0a0914]/50 py-24 sm:py-32"
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute right-0 top-1/2 h-[460px] w-[460px] -translate-y-1/2 rounded-full bg-[#8855FF]/10 blur-[120px]"
      />

      <div className="relative z-10 mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-10 lg:gap-12 items-center">
          {/* Left Copy & Speedup Callouts */}
          <motion.div
            initial={{ opacity: 0, y: 20 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.35 }}
            className="lg:col-span-5"
          >
            <span className="inline-flex items-center gap-2 text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
              <Zap className="h-3.5 w-3.5" aria-hidden="true" />
              Measured Performance
            </span>

            <h2
              id="speed-title"
              className="mt-3 text-3xl sm:text-4xl xl:text-[2.75rem] font-bold tracking-tight leading-[1.1] text-white"
            >
              From baseline to{' '}
              <span className="text-gradient-purple font-mono tabular-nums whitespace-nowrap">
                748.5 MiB/s
              </span>{' '}
              encrypted <span className="whitespace-nowrap">disk-to-disk</span>
            </h2>

            <p className="mt-4 text-sm sm:text-base leading-relaxed text-[#a8a1c7]">
              Every bar represents real encrypted loopback measurements from RustLink builds on the
              same host — reading incompressible bytes from disk, encrypting with TLS 1.3{' '}
              <span className="font-mono text-[#d8cbff]">AES-128-GCM</span>, writing to disk, and
              verifying <span className="font-mono text-[#d8cbff]">BLAKE3</span>.
            </p>

            <div className="mt-7 grid grid-cols-1 sm:grid-cols-2 gap-3.5">
              {SPEEDUP_HIGHLIGHTS.map((item) => (
                <div
                  key={item.multiplier}
                  className="rounded-2xl border border-[#8855FF]/25 bg-[#151226]/85 p-4 shadow-[0_12px_36px_rgba(0,0,0,0.35)]"
                >
                  <div className="font-mono text-2xl sm:text-3xl font-extrabold tracking-tight text-gradient tabular-nums">
                    {item.multiplier}
                  </div>
                  <div className="mt-1 text-xs font-semibold text-white">{item.label}</div>
                  <div className="mt-1 font-mono text-[11px] text-[#9e96bf] tabular-nums">
                    {item.detail}
                  </div>
                </div>
              ))}
            </div>

            <div className="mt-6 flex items-start gap-3 rounded-2xl border border-white/[0.08] bg-[#0b0a14]/75 p-4 text-xs leading-relaxed text-[#a8a1c7]">
              <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[#a78bfa]" aria-hidden="true" />
              <p>
                <strong className="font-semibold text-white">No unverified competitor bars.</strong>{' '}
                We do not plot head-to-head numbers against AirDrop, Quick Share, LocalSend, KDE
                Connect, or Syncthing without reproducible physical-LAN testing.
              </p>
            </div>
          </motion.div>

          {/* Right Interactive Benchmark Chart Card */}
          <motion.div
            ref={chartRef}
            initial={{ opacity: 0, y: 24 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 'some' }}
            transition={{ duration: 0.38, delay: 0.04 }}
            className="lg:col-span-7"
          >
            <div className="glass-card overflow-hidden rounded-3xl border-white/[0.1] p-5 sm:p-7">
              {/* Header & Controls */}
              <div className="flex flex-col gap-4 border-b border-white/[0.07] pb-5">
                <div className="flex flex-col sm:flex-row sm:items-start justify-between gap-3">
                  <div>
                    <h3 id="bench-chart-heading" className="text-lg sm:text-xl font-bold text-white">
                      {dataset.heading}
                    </h3>
                    <p className="mt-1 text-xs text-[#9e96bf]">{dataset.subtitle}</p>
                  </div>

                  {/* Unit Toggle */}
                  <div
                    role="group"
                    aria-label="Throughput unit"
                    className="inline-flex self-start rounded-xl border border-white/10 bg-[#0b0a14]/90 p-1"
                  >
                    {(['mib', 'gbps'] as const).map((u) => {
                      const active = unit === u;
                      return (
                        <button
                          key={u}
                          type="button"
                          aria-pressed={active}
                          onClick={() => setUnit(u)}
                          className={`rounded-lg px-2.5 py-1 font-mono text-[11px] font-semibold transition ${
                            active
                              ? 'bg-[#8855FF] text-white shadow-[0_0_12px_rgba(136,85,255,0.45)]'
                              : 'text-[#9e96bf] hover:text-white'
                          }`}
                        >
                          {u === 'mib' ? 'MiB/s' : 'Gbps'}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Dataset Tabs */}
                <div
                  role="tablist"
                  aria-label="Benchmark dataset"
                  onKeyDown={handleTabKeyDown}
                  className="inline-flex w-full sm:w-auto flex-wrap gap-1 rounded-xl border border-white/10 bg-[#0b0a14]/90 p-1"
                >
                  {BENCHMARK_ORDER.map((key) => {
                    const ds = BENCHMARK_DATASETS[key];
                    const active = datasetKey === key;
                    return (
                      <button
                        key={key}
                        type="button"
                        role="tab"
                        id={`bench-tab-${key}`}
                        aria-selected={active}
                        aria-controls="bench-chart-panel"
                        tabIndex={active ? 0 : -1}
                        onClick={() => setDatasetKey(key)}
                        className={`relative flex-1 sm:flex-none rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
                          active ? 'text-white' : 'text-[#9e96bf] hover:text-white'
                        }`}
                      >
                        {active && (
                          <motion.span
                            layoutId="speed-dataset-tab"
                            transition={{ type: 'spring', stiffness: 420, damping: 32 }}
                            className="absolute inset-0 rounded-lg bg-[#8855FF]/30 border border-[#8855FF]/55"
                          />
                        )}
                        <span className="relative z-10 whitespace-nowrap">{ds.tabLabel}</span>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Animated Bars */}
              <div
                id="bench-chart-panel"
                role="tabpanel"
                aria-labelledby={`bench-tab-${datasetKey}`}
                aria-live="polite"
                className="mt-6 space-y-4"
              >
                {dataset.bars.map((bar, idx) => {
                  const pct = Math.max(2, (bar.valueMiB / dataset.maxMiB) * 100);
                  const isHighlight = bar.tone === 'peak' || bar.tone === 'green';
                  return (
                    <div key={`${datasetKey}-${bar.id}`} className="space-y-1.5">
                      <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                        <div className="flex flex-wrap items-center gap-2 min-w-0">
                          <span
                            className={`text-xs sm:text-[13px] ${
                              isHighlight ? 'font-bold text-white' : 'font-medium text-[#d8d3eb]'
                            }`}
                          >
                            {bar.name}
                          </span>
                          {bar.badge && (
                            <span
                              className={`inline-flex items-center rounded-full border px-2 py-0.5 font-mono text-[10px] font-bold tracking-wide ${BADGE_CLASSES[bar.tone]}`}
                            >
                              {bar.badge}
                            </span>
                          )}
                        </div>
                        <span
                          className={`font-mono text-xs sm:text-sm font-bold tabular-nums shrink-0 ${
                            bar.tone === 'green'
                              ? 'text-[#86efac]'
                              : bar.tone === 'peak'
                                ? 'text-[#ddd6fe]'
                                : 'text-[#c9c3e2]'
                          }`}
                        >
                          {formatSpeed(bar.valueMiB, unit)}
                        </span>
                      </div>

                      <div className="h-3 overflow-hidden rounded-full bg-white/[0.06] ring-1 ring-inset ring-white/[0.05]">
                        <motion.div
                          initial={{ width: prefersReduced ? `${pct}%` : '0%' }}
                          animate={{ width: inView || prefersReduced ? `${pct}%` : '0%' }}
                          transition={
                            prefersReduced
                              ? { duration: 0 }
                              : {
                                  duration: 0.72,
                                  delay: idx * 0.065,
                                  ease: [0.22, 1, 0.36, 1],
                                }
                          }
                          className={`h-full rounded-full ${BAR_FILL_CLASSES[bar.tone]}`}
                        />
                      </div>

                      {bar.detail && (
                        <div className="font-mono text-[11px] text-[#8f88b0]">{bar.detail}</div>
                      )}
                    </div>
                  );
                })}
              </div>

              {/* Footer with Reproducible Command */}
              <div className="mt-7 flex flex-col gap-3 border-t border-white/[0.07] pt-4">
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-white/[0.07] bg-[#090812]/80 px-3 py-2">
                  <div className="flex items-center gap-2 min-w-0 font-mono text-[11px] text-[#c4b5fd]">
                    <Terminal className="h-3.5 w-3.5 shrink-0 text-[#8855FF]" aria-hidden="true" />
                    <code className="truncate">{dataset.reproCmd}</code>
                  </div>
                  <button
                    type="button"
                    onClick={handleCopyCmd}
                    aria-label={`Copy command ${dataset.reproCmd}`}
                    className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] font-medium text-white transition hover:bg-white/10"
                  >
                    {copiedCmd ? (
                      <>
                        <Check className="h-3 w-3 text-[#22c55e]" aria-hidden="true" />
                        Copied!
                      </>
                    ) : (
                      <>
                        <Copy className="h-3 w-3" aria-hidden="true" />
                        Copy
                      </>
                    )}
                  </button>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[#8f88b0]">
                  <span>AMD Ryzen 7 6800H · Windows 11 · rustc 1.100.1 --release</span>
                  <a
                    href={SITE_CONFIG.benchmarksUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 font-semibold text-[#c4b5fd] hover:text-white"
                  >
                    Reproduce
                    <ArrowUpRight className="h-3.5 w-3.5" aria-hidden="true" />
                  </a>
                </div>
              </div>
            </div>
          </motion.div>
        </div>
      </div>
    </section>
  );
}
