import { motion } from 'framer-motion';
import { Coffee, Heart } from 'lucide-react';
import { SITE_CONFIG } from '../config/site';
import { MagneticButton } from './MagneticButton';

export function SupportSection() {
  return (
    <section id="support" className="relative py-20 sm:py-28">
      <div className="mx-auto max-w-4xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 0.3 }}
          transition={{ duration: 0.5 }}
          className="glass-card relative overflow-hidden rounded-3xl border-[#8855FF]/25 p-8 sm:p-12 text-center"
        >
          <div
            aria-hidden="true"
            className="pointer-events-none absolute left-1/2 -top-20 h-56 w-[420px] -translate-x-1/2 rounded-full bg-[#8855FF]/20 blur-[90px]"
          />
          <div className="relative z-10">
            <div className="mx-auto inline-flex h-12 w-12 items-center justify-center rounded-2xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
              <Heart className="h-5 w-5" />
            </div>
            <h2 className="mt-5 text-2xl sm:text-4xl font-bold tracking-tight text-white">
              Built with passion. Supported by the community.
            </h2>
            <p className="mx-auto mt-3 max-w-xl text-sm sm:text-base leading-relaxed text-[#b2abd0]">
              RustLink is free to use. A small coffee is a big motivation for an independent
              developer.
            </p>
            <div className="mt-7 flex justify-center">
              <MagneticButton
                href={SITE_CONFIG.buyMeACoffeeUrl}
                target="_blank"
                rel="noreferrer"
                className="rounded-full bg-[#8855FF] px-6 py-3.5 text-sm font-semibold text-white shadow-[0_0_32px_rgba(136,85,255,0.45)] hover:bg-[#9a6dff]"
              >
                <Coffee className="h-4 w-4" />
                Buy Me a Coffee
              </MagneticButton>
            </div>
            <p className="mt-4 text-xs text-[#857da6]">
              Always optional — downloads and features stay 100% free whether you donate or not.
            </p>
          </div>
        </motion.div>
      </div>
    </section>
  );
}
