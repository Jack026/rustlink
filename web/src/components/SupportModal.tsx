import { AnimatePresence, motion } from 'framer-motion';
import { Coffee, CheckCircle2, X } from 'lucide-react';
import { useEffect } from 'react';
import { SITE_CONFIG } from '../config/site';

interface SupportModalProps {
  open: boolean;
  assetLabel: string | null;
  onClose: () => void;
}

/**
 * Non-blocking optional Buy Me a Coffee card shown *after* the download immediately begins.
 * Zero timer, zero paywall, zero guilt copy.
 */
export function SupportModal({ open, assetLabel, onClose }: SupportModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          role="dialog"
          aria-modal="false"
          aria-label="Optional developer support"
          initial={{ opacity: 0, y: 28, scale: 0.96 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: 18, scale: 0.97 }}
          transition={{ type: 'spring', stiffness: 360, damping: 28 }}
          className="fixed bottom-5 right-5 left-5 sm:left-auto z-50 sm:w-[440px] rounded-2xl border border-[#8855FF]/35 bg-[#110f20]/95 p-5 shadow-[0_24px_80px_rgba(0,0,0,0.7),0_0_40px_rgba(136,85,255,0.2)] backdrop-blur-xl"
        >
          <button
            type="button"
            onClick={onClose}
            aria-label="Dismiss support message"
            className="absolute right-3.5 top-3.5 rounded-lg p-1.5 text-white/50 transition hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>

          <div className="mb-3 flex items-center gap-2 text-xs font-medium text-[#22c55e]">
            <CheckCircle2 className="h-4 w-4" />
            <span>
              {assetLabel
                ? `Opening ${assetLabel} on GitHub Releases`
                : 'Opening RustLink on GitHub Releases'}
            </span>
          </div>

          <h3 className="text-lg font-bold text-white">Enjoying RustLink?</h3>
          <p className="mt-1.5 text-sm leading-relaxed text-[#b7b0d6]">
            RustLink is free and open source. Your support helps me keep building and improving it.
          </p>

          <div className="mt-4 flex flex-col-reverse sm:flex-row gap-2.5">
            <button
              type="button"
              onClick={onClose}
              className="whitespace-nowrap rounded-xl bg-white/10 px-4 py-2.5 text-[13px] font-semibold text-white transition hover:bg-white/15 sm:flex-1"
            >
              Maybe later — keep it free
            </button>
            <a
              href={SITE_CONFIG.buyMeACoffeeUrl}
              target="_blank"
              rel="noreferrer"
              onClick={onClose}
              className="inline-flex whitespace-nowrap items-center justify-center gap-1.5 rounded-xl bg-[#8855FF] px-4 py-2.5 text-[13px] font-semibold text-white shadow-[0_0_24px_rgba(136,85,255,0.35)] transition hover:bg-[#9b6fff] sm:flex-none"
            >
              <Coffee className="h-4 w-4 shrink-0" />
              Buy me a coffee
            </a>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
