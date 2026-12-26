import { AnimatePresence, motion } from 'framer-motion';
import { Download, Menu, X } from 'lucide-react';
import { GithubIcon } from './GithubIcon';
import { useEffect, useState } from 'react';
import { SITE_CONFIG } from '../config/site';
import { LogoMark } from './LogoMark';

interface NavbarProps {
  onDownloadClick: () => void;
}

const NAV_LINKS = [
  { href: '#showcase', label: 'Preview' },
  { href: '#features', label: 'Features' },
  { href: '#how-it-works', label: 'How it works' },
  { href: '#download', label: 'Download' },
  { href: '#faq', label: 'FAQ' },
];

export function Navbar({ onDownloadClick }: NavbarProps) {
  const [open, setOpen] = useState(false);
  const [scrolled, setScrolled] = useState(false);

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 18);
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  return (
    <>
      <header
        className={`fixed top-0 inset-x-0 z-50 transition-all duration-300 ${
          scrolled ? 'glass-nav' : 'bg-transparent border-b border-transparent'
        }`}
      >
        <div className="mx-auto flex h-16 max-w-7xl items-center justify-between px-4 sm:px-6 lg:px-8">
          <a
            href="#top"
            className="flex items-center gap-2.5 text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-[#8855FF] rounded-lg"
          >
            <LogoMark size={32} />
            <span className="text-lg font-bold tracking-tight">RustLink</span>
            <span className="hidden sm:inline-block rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[11px] font-medium text-[#c4b5fd]">
              {SITE_CONFIG.version}
            </span>
          </a>

          <nav className="hidden md:flex items-center gap-7" aria-label="Main navigation">
            {NAV_LINKS.map((link) => (
              <a
                key={link.href}
                href={link.href}
                className="text-sm font-medium text-[#b3acd1] transition-colors hover:text-white"
              >
                {link.label}
              </a>
            ))}
          </nav>

          <div className="hidden md:flex items-center gap-3">
            <a
              href={SITE_CONFIG.repoUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 rounded-full border border-white/12 bg-white/5 px-3.5 py-2 text-sm font-medium text-white/90 transition hover:border-white/25 hover:bg-white/10"
            >
              <GithubIcon className="h-4 w-4" />
              GitHub
            </a>
            <button
              type="button"
              onClick={onDownloadClick}
              className="inline-flex items-center gap-1.5 rounded-full bg-[#8855FF] px-4 py-2 text-sm font-semibold text-white shadow-[0_0_24px_rgba(136,85,255,0.42)] transition hover:bg-[#996bff]"
            >
              <Download className="h-4 w-4" />
              Download Free
            </button>
          </div>

          <button
            type="button"
            className="md:hidden inline-flex h-10 w-10 items-center justify-center rounded-xl border border-white/10 bg-white/5 text-white"
            onClick={() => setOpen((v) => !v)}
            aria-label={open ? 'Close menu' : 'Open menu'}
            aria-expanded={open}
          >
            {open ? <X className="h-5 w-5" /> : <Menu className="h-5 w-5" />}
          </button>
        </div>
      </header>

      <AnimatePresence>
        {open && (
          <>
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              onClick={() => setOpen(false)}
              className="fixed inset-0 z-40 bg-black/70 md:hidden"
            />
            <motion.div
              initial={{ opacity: 0, y: -12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -12 }}
              transition={{ duration: 0.2 }}
              className="fixed top-16 inset-x-0 z-50 border-b border-white/10 bg-[#0c0b16] p-5 shadow-2xl md:hidden"
            >
              <nav className="flex flex-col divide-y divide-white/5" aria-label="Mobile navigation">
                {NAV_LINKS.map((link) => (
                  <a
                    key={link.href}
                    href={link.href}
                    onClick={() => setOpen(false)}
                    className="py-3 text-base font-medium text-white/90 hover:text-[#c4b5fd]"
                  >
                    {link.label}
                  </a>
                ))}
              </nav>
              <div className="mt-4 flex flex-col gap-2.5">
                <button
                  type="button"
                  onClick={() => {
                    setOpen(false);
                    onDownloadClick();
                  }}
                  className="inline-flex items-center justify-center gap-2 rounded-xl bg-[#8855FF] py-3 text-sm font-semibold text-white"
                >
                  <Download className="h-4 w-4" />
                  Download RustLink — Free
                </button>
                <a
                  href={SITE_CONFIG.repoUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center justify-center gap-2 rounded-xl border border-white/12 bg-white/5 py-3 text-sm font-medium text-white"
                >
                  <GithubIcon className="h-4 w-4" />
                  Explore on GitHub
                </a>
              </div>
            </motion.div>
          </>
        )}
      </AnimatePresence>
    </>
  );
}
