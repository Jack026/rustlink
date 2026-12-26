import { motion, MotionConfig, useScroll, useSpring } from 'framer-motion';
import { ArrowDown, ArrowRight, Check, Download } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { CompatibilitySection } from './components/CompatibilitySection';
import { DownloadSection } from './components/DownloadSection';
import { FaqSection } from './components/FaqSection';
import { FeaturesSection } from './components/FeaturesSection';
import { Footer } from './components/Footer';
import { GithubIcon } from './components/GithubIcon';
import { HeroScene3D } from './components/HeroScene3D';
import { HowItWorks } from './components/HowItWorks';
import { MagneticButton } from './components/MagneticButton';
import { Navbar } from './components/Navbar';
import { OpenSourceSection } from './components/OpenSourceSection';
import { ProductShowcase } from './components/ProductShowcase';
import { SecuritySection } from './components/SecuritySection';
import { SpeedSection } from './components/SpeedSection';
import { StatsStrip } from './components/StatsStrip';
import { SupportModal } from './components/SupportModal';
import { SupportSection } from './components/SupportSection';
import { SITE_CONFIG } from './config/site';

const TRUST_ASSURANCES = [
  '100% Offline',
  'No Admin / No Root',
  'MIT / Apache-2.0',
  '~20.1 MB Idle RAM',
];

export function App() {
  const [supportOpen, setSupportOpen] = useState(false);
  const [lastAssetLabel, setLastAssetLabel] = useState<string | null>(null);
  const [liveMessage, setLiveMessage] = useState('');
  const glowRef = useRef<HTMLDivElement>(null);

  const { scrollYProgress } = useScroll();
  const scaleX = useSpring(scrollYProgress, { stiffness: 180, damping: 30, restDelta: 0.001 });

  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      if (!glowRef.current) return;
      const x = (e.clientX / window.innerWidth) * 100;
      const y = (e.clientY / window.innerHeight) * 100;
      glowRef.current.style.background = `radial-gradient(640px circle at ${x}% ${y}%, rgba(136,85,255,0.08), transparent 65%)`;
    };
    window.addEventListener('pointermove', onMove, { passive: true });
    return () => window.removeEventListener('pointermove', onMove);
  }, []);

  const announce = useCallback((msg: string) => {
    setLiveMessage('');
    window.requestAnimationFrame(() => {
      setLiveMessage(msg);
    });
  }, []);

  const triggerDownload = (label: string, url: string) => {
    // Immediate download — zero timers, zero paywall, zero blocking.
    window.open(url, '_blank', 'noopener,noreferrer');
    setLastAssetLabel(label);
    setSupportOpen(true);
  };

  const scrollToSection = (id: string) => {
    document.getElementById(id)?.scrollIntoView({ behavior: 'smooth' });
  };

  return (
    <MotionConfig reducedMotion="user">
      <div id="top" className="relative min-h-screen bg-[#080810] text-white">
        <a href="#main" className="skip-link">
          Skip to main content
        </a>

        {/* Subtle cursor-following atmospheric violet light */}
        <div
          ref={glowRef}
          aria-hidden="true"
          className="pointer-events-none fixed inset-0 z-0 transition-opacity duration-500"
          style={{
            background:
              'radial-gradient(640px circle at 50% 20%, rgba(136,85,255,0.08), transparent 65%)',
          }}
        />
        <div aria-hidden="true" className="pointer-events-none fixed inset-0 z-0 bg-grid-subtle" />

        {/* Scroll progress hairline */}
        <motion.div
          style={{ scaleX, transformOrigin: '0% 50%' }}
          className="fixed top-0 left-0 right-0 z-[60] h-[2px] bg-gradient-to-r from-[#8855FF] via-[#a78bfa] to-[#22c55e]"
        />

        <Navbar onDownloadClick={() => scrollToSection('download')} />

        <main id="main" className="relative z-10">
          {/* === HERO === */}
          <section className="relative pt-28 pb-10 sm:pt-32 sm:pb-14">
            <div
              aria-hidden="true"
              className="animate-ambient pointer-events-none absolute left-1/2 top-16 h-[420px] w-[760px] -translate-x-1/2 rounded-full bg-[#8855FF]/15 blur-[130px]"
            />

            <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
              <div className="grid grid-cols-1 lg:grid-cols-12 gap-10 lg:gap-8 items-center">
                <motion.div
                  initial={{ opacity: 0, y: 20 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ duration: 0.6 }}
                  className="lg:col-span-5 text-center lg:text-left"
                >
                  <span className="inline-flex flex-wrap items-center justify-center gap-2 rounded-full border border-[#8855FF]/35 bg-[#8855FF]/10 px-3.5 py-1 text-xs font-medium text-[#d8cbff]">
                    <span className="h-2 w-2 rounded-full bg-[#22c55e] shadow-[0_0_8px_#22c55e]" />
                    <span className="font-mono">{SITE_CONFIG.version}</span>
                    <span className="text-white/35">·</span>
                    <span>Free &amp; Open Source</span>
                    <span className="hidden sm:inline text-white/35">·</span>
                    <span className="hidden sm:inline">Windows ↔ Android</span>
                  </span>

                  <h1 className="mt-6 text-4xl sm:text-5xl xl:text-[3.5rem] font-extrabold tracking-tight leading-[1.06] text-white">
                    Blazing fast.
                    <br />
                    <span className="text-gradient">Zero-trust secure.</span>
                  </h1>

                  <p className="mt-5 text-base sm:text-lg leading-relaxed text-[#b2abd0]">
                    100% offline file &amp; folder sharing built in Rust — 4-stream{' '}
                    <span className="font-mono text-[0.92em] text-[#e2daff]">TCP+TLS 1.3</span>{' '}
                    peaking at{' '}
                    <span className="font-mono font-semibold text-white tabular-nums">
                      748.5 MiB/s
                    </span>{' '}
                    loopback, verified end-to-end with{' '}
                    <span className="font-mono text-[0.92em] text-[#86efac]">BLAKE3</span>. Zero
                    cloud, zero accounts, zero ads.
                  </p>

                  <div className="mt-8 flex flex-col sm:flex-row items-center lg:items-start justify-center lg:justify-start gap-3.5">
                    <MagneticButton
                      onClick={() => scrollToSection('download')}
                      className="w-full sm:w-auto rounded-full bg-[#8855FF] px-6 py-3.5 text-sm font-semibold text-white shadow-[0_0_32px_rgba(136,85,255,0.45)] hover:bg-[#9b6fff]"
                    >
                      <Download className="h-4 w-4" />
                      Download Free
                    </MagneticButton>
                    <MagneticButton
                      href={SITE_CONFIG.repoUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="w-full sm:w-auto rounded-full border border-white/15 bg-white/5 px-6 py-3.5 text-sm font-semibold text-white hover:bg-white/10"
                    >
                      <GithubIcon className="h-4 w-4" />
                      Explore on GitHub
                      <ArrowRight className="h-4 w-4" />
                    </MagneticButton>
                  </div>

                  <div className="mt-5 flex justify-center lg:justify-start">
                    <button
                      type="button"
                      onClick={() => scrollToSection('speed')}
                      className="inline-flex items-center gap-1.5 text-xs font-medium text-[#c4b5fd] transition hover:text-white"
                    >
                      <ArrowDown className="h-3.5 w-3.5 text-[#8855FF]" aria-hidden="true" />
                      Jump to measured speed benchmarks
                    </button>
                  </div>

                  <ul
                    aria-label="Key assurances"
                    className="mt-6 flex flex-wrap items-center justify-center lg:justify-start gap-x-5 gap-y-2 text-xs text-[#9890b8]"
                  >
                    {TRUST_ASSURANCES.map((item) => (
                      <li key={item} className="inline-flex items-center gap-1.5">
                        <Check className="h-3.5 w-3.5 text-[#22c55e]" aria-hidden="true" />
                        <span>{item}</span>
                      </li>
                    ))}
                  </ul>
                </motion.div>

                <motion.div
                  initial={{ opacity: 0, scale: 0.96 }}
                  animate={{ opacity: 1, scale: 1 }}
                  transition={{ duration: 0.7, delay: 0.08 }}
                  className="lg:col-span-7"
                >
                  <HeroScene3D />
                </motion.div>
              </div>
            </div>
          </section>

          <StatsStrip />
          <SpeedSection onAnnounce={announce} />
          <FeaturesSection />
          <SecuritySection />
          <CompatibilitySection />
          <ProductShowcase />
          <HowItWorks />
          <DownloadSection onDownload={triggerDownload} onAnnounce={announce} />
          <OpenSourceSection />
          <FaqSection />
          <SupportSection />
        </main>

        <Footer />

        <SupportModal
          open={supportOpen}
          assetLabel={lastAssetLabel}
          onClose={() => setSupportOpen(false)}
        />

        {/* Screen-reader live region for copy actions */}
        <div className="sr-only" role="status" aria-live="polite" aria-atomic="true">
          {liveMessage}
        </div>
      </div>
    </MotionConfig>
  );
}
