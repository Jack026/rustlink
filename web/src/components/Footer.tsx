import { Coffee, Mail } from 'lucide-react';
import { GithubIcon } from './GithubIcon';
import { SITE_CONFIG } from '../config/site';
import { LogoMark } from './LogoMark';

export function Footer() {
  return (
    <footer className="border-t border-white/[0.07] bg-[#06060c] py-14">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <div className="flex flex-col md:flex-row md:items-center justify-between gap-8">
          <div>
            <div className="flex items-center gap-2.5">
              <LogoMark size={30} animate={false} />
              <span className="text-lg font-bold text-white">RustLink</span>
              <span className="rounded-full border border-white/10 bg-white/5 px-2 py-0.5 font-mono text-[10px] text-[#c4b5fd]">
                {SITE_CONFIG.version}
              </span>
            </div>
            <p className="mt-3 max-w-sm text-sm text-[#9890b8]">
              RustLink is free. Your files move freely. Support is always optional.
            </p>
          </div>

          <div className="flex flex-wrap gap-x-6 gap-y-3 text-sm text-[#a8a1c7]">
            <a href="#speed" className="hover:text-white">
              Speed
            </a>
            <a href="#security" className="hover:text-white">
              Security
            </a>
            <a
              href={SITE_CONFIG.benchmarksUrl}
              target="_blank"
              rel="noreferrer"
              className="hover:text-white"
            >
              Benchmarks
            </a>
            <a
              href={SITE_CONFIG.repoUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 hover:text-white"
            >
              <GithubIcon className="h-4 w-4" />
              GitHub
            </a>
            <a
              href={`${SITE_CONFIG.repoUrl}#readme`}
              target="_blank"
              rel="noreferrer"
              className="hover:text-white"
            >
              Documentation
            </a>
            <a
              href={SITE_CONFIG.issuesUrl}
              target="_blank"
              rel="noreferrer"
              className="hover:text-white"
            >
              Issues
            </a>
            <a
              href={SITE_CONFIG.buyMeACoffeeUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 hover:text-[#c4b5fd]"
            >
              <Coffee className="h-4 w-4" />
              Buy Me a Coffee
            </a>
            <a
              href={`mailto:${SITE_CONFIG.contactEmail}`}
              className="inline-flex items-center gap-1.5 hover:text-white"
            >
              <Mail className="h-4 w-4" />
              Contact
            </a>
          </div>
        </div>

        <div className="mt-10 flex flex-col sm:flex-row sm:items-center justify-between gap-2 border-t border-white/[0.06] pt-6 text-xs text-[#736c92]">
          <span>Licensed under {SITE_CONFIG.license}. Built with Rust.</span>
          <span className="font-mono">
            748.5 MiB/s loopback · TLS 1.3 + BLAKE3 · Zero telemetry
          </span>
        </div>
      </div>
    </footer>
  );
}
