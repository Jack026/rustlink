import { AnimatePresence, motion } from 'framer-motion';
import { Download, Menu, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { SITE_CONFIG } from '../config/site';
import { GithubIcon } from './GithubIcon';
import { LogoMark } from './LogoMark';

interface NavbarProps {
  onDownloadClick: () => void;
}

const NAV_LINKS = [
  { href: '#speed', label: 'Speed' },
  { href: '#features', label: 'Features' },
  { href: '#security', label: 'Security' },
  { href: '#showcase', label: 'Preview' },
  { href: '#how-it-works', label: 'How It Works' },
  { href: '#download', label: 'Download' },
  { href: '#faq', label: 'FAQ' },
];

export function Navbar({ onDownloadClick }: NavbarProps) {
  const [open, setOpen] = useState(false);
  const [scrolled, setScrolled] = useState(false);
  const [activeHref, setActiveHref] = useState<string>('');

  useEffect(() => {
    const onScroll = () => {
      setScrolled(window.scrollY > 18);
      if (window.scrollY < 160) {
        setActiveHref('');
      }
    };
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);

  useEffect(() => {
    const sections = NAV_LINKS.map((link) => document.querySelector(link.href)).filter(
      (el): el is Element => el !== null,
    );
    if (!sections.length || !('IntersectionObserver' in window)) return;

    const observer = new IntersectionObserver(
      (entries) => {
        if (window.scrollY < 160) {
          setActiveHref('');
          return;
        }
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          setActiveHref(`#${entry.target.id}`);
        });
      },
      { rootMargin: '-38% 0px -52% 0px', threshold: 0 },
    );

    sections.forEach((section) => observer.observe(section));
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onResize = () => {
      if (window.innerWidth >= 1024) setOpen(false);
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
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
            className="flex items-center gap-2.5 text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-[#8855FF] rounded-lg shrink-0"
          >
            <LogoMark size={32} />
            <span className="text-lg font-bold tracking-tight">RustLink</span>
            <span className="hidden sm:inline-block rounded-full border border-white/10 bg-white/5 px-2 py-0.5 font-mono text-[11px] font-medium text-[#c4b5fd]">
              {SITE_CONFIG.version}
            </span>
          </a>

          <nav className="hidden lg:flex items-center gap-6" aria-label="Main navigation">
            {NAV_LINKS.map((link) => {
              const isActive = activeHref === link.href;
              return (
                <a
                  key={link.href}
                  href={link.href}
                  aria-current={isActive ? 'location' : undefined}
                  className={`relative py-1 text-sm font-medium transition-colors whitespace-nowrap ${
                    isActive ? 'text-white' : 'text-[#b3acd1] hover:text-white'
                  }`}
                >
                  {link.label}
                  {isActive && (
                    <motion.span
                      layoutId="nav-active-underline"
                      transition={{ type: 'spring', stiffness: 420, damping: 34 }}
                      className="absolute inset-x-0 -bottom-0.5 h-[2px] rounded-full bg-gradient-to-r from-[#8855FF] to-[#c4b5fd]"
                    />
                  )}
                </a>
              );
            })}
          </nav>

          <div className="hidden lg:flex items-center gap-2.5 shrink-0">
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
              className="inline-flex items-center gap-1.5 rounded-full bg-[#8855FF] px-4 py-2 text-sm font-semibold text-white shadow-[0_0_24px_rgba(136,85,255,0.42)] transition hover:bg-[#996bff] whitespace-nowrap"
            >
              <Download className="h-4 w-4" />
              Download Free
            </button>
          </div>

          <button
            type="button"
            className="lg:hidden inline-flex h-10 w-10 items-center justify-center rounded-xl border border-white/10 bg-white/5 text-white"
            onClick={() => setOpen((v) => !v)}
            aria-label={open ? 'Close menu' : 'Open menu'}
            aria-expanded={open}
            aria-controls="mobile-drawer"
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
              className="fixed inset-0 z-40 bg-black/70 lg:hidden"
            />
            <motion.div
              id="mobile-drawer"
              initial={{ opacity: 0, y: -12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -12 }}
              transition={{ duration: 0.2 }}
              className="fixed top-16 inset-x-0 z-50 border-b border-white/10 bg-[#0c0b16] p-5 shadow-2xl lg:hidden"
            >
              <nav className="flex flex-col divide-y divide-white/5" aria-label="Mobile navigation">
                {NAV_LINKS.map((link) => (
                  <a
                    key={link.href}
                    href={link.href}
                    onClick={() => setOpen(false)}
                    className={`py-3 text-base font-medium hover:text-[#c4b5fd] ${
                      activeHref === link.href ? 'text-[#c4b5fd]' : 'text-white/90'
                    }`}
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
