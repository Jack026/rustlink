import { motion, MotionConfig, useScroll, useSpring } from 'framer-motion';
import { ArrowRight, Download, ShieldCheck } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { GithubIcon } from './components/GithubIcon';
import { CompatibilitySection } from './components/CompatibilitySection';
import { DownloadSection } from './components/DownloadSection';
import { FaqSection } from './components/FaqSection';
import { FeaturesSection } from './components/FeaturesSection';
import { Footer } from './components/Footer';
import { HeroScene3D } from './components/HeroScene3D';
import { HowItWorks } from './components/HowItWorks';
import { MagneticButton } from './components/MagneticButton';
import { Navbar } from './components/Navbar';
import { OpenSourceSection } from './components/OpenSourceSection';
import { ProductShowcase } from './components/ProductShowcase';
import { SupportModal } from './components/SupportModal';
import { SupportSection } from './components/SupportSection';
import { SITE_CONFIG } from './config/site';

export function App() {
  const [supportOpen, setSupportOpen] = useState(false);
  const [lastAssetLabel, setLastAssetLabel] = useState<string | null>(null);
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

  const triggerDownload = (label: string, url: string) => {
    // Immediate download — zero timers, zero paywall, zero blocking.
    window.open(url, '_blank', 'noopener,noreferrer');
    setLastAssetLabel(label);
    setSupportOpen(true);
  };

  const scrollToDownload = () => {
    document.getElementById('download')?.scrollIntoView({ behavior: 'smooth' });
  };

  return (
    <MotionConfig reducedMotion="user">
      <div id="top" className="relative min-h-screen bg-[#080810] text-white">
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
          className="fixed top-0 left-0 right-0 z-[60] h-[2px] bg-gradient-to-r from-[#8855FF] via-[#a78bfa] to-[#5b8cff]"
        />

        <Navbar onDownloadClick={scrollToDownload} />

        <main className="relative z-10">
          {/* === HERO === */}
          <section className="relative pt-28 pb-16 sm:pt-32 sm:pb-24">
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
                  <span className="inline-flex items-center gap-2 rounded-full border border-[#8855FF]/35 bg-[#8855FF]/10 px-3.5 py-1 text-xs font-medium text-[#d8cbff]">
                    <span className="h-2 w-2 rounded-full bg-[#22c55e] shadow-[0_0_8px_#22c55e]" />
                    {SITE_CONFIG.version} · Open Source · Free Forever
                  </span>

                  <h1 className="mt-6 text-4xl sm:text-5xl xl:text-[3.5rem] font-extrabold tracking-tight leading-[1.06] text-gradient">
                    Your files. Your devices. One connection.
                  </h1>

                  <p className="mt-5 text-base sm:text-lg leading-relaxed text-[#b2abd0]">
                    Meet RustLink — a simple, powerful way to move files between Windows and
                    Android.
                  </p>

                  <div className="mt-8 flex flex-col sm:flex-row items-center lg:items-start justify-center lg:justify-start gap-3.5">
                    <MagneticButton
                      onClick={scrollToDownload}
                      className="w-full sm:w-auto rounded-full bg-[#8855FF] px-6 py-3.5 text-sm font-semibold text-white shadow-[0_0_32px_rgba(136,85,255,0.45)] hover:bg-[#9b6fff]"
                    >
                      <Download className="h-4 w-4" />
                      Download RustLink — Free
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

                  <div className="mt-7 flex flex-wrap items-center justify-center lg:justify-start gap-x-5 gap-y-2 text-xs text-[#9890b8]">
                    <span className="inline-flex items-center gap-1.5">
                      <ShieldCheck className="h-3.5 w-3.5 text-[#22c55e]" />
                      TLS 1.3 + BLAKE3
                    </span>
                    <span>Offline local transfer</span>
                    <span>No account or ads</span>
                  </div>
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

          <CompatibilitySection />
          <ProductShowcase />
          <FeaturesSection />
          <HowItWorks />
          <DownloadSection onDownload={triggerDownload} />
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
      </div>
    </MotionConfig>
  );
}
