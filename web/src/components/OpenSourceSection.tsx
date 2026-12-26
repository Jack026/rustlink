import { motion } from 'framer-motion';
import { GitFork, Shield, Star } from 'lucide-react';
import { GithubIcon } from './GithubIcon';
import { SITE_CONFIG } from '../config/site';

export function OpenSourceSection() {
  return (
    <section className="relative py-20">
      <div className="mx-auto max-w-6xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 0.25 }}
          transition={{ duration: 0.5 }}
          className="glass-card relative overflow-hidden rounded-3xl p-8 sm:p-12"
        >
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -right-24 -top-24 h-72 w-72 rounded-full bg-[#8855FF]/20 blur-[90px]"
          />
          <div className="relative z-10 flex flex-col lg:flex-row lg:items-center justify-between gap-8">
            <div className="max-w-2xl">
              <div className="inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs font-medium text-[#c4b5fd]">
                <Shield className="h-3.5 w-3.5 text-[#22c55e]" />
                Transparent &amp; Open Source · {SITE_CONFIG.license}
              </div>
              <h2 className="mt-4 text-2xl sm:text-4xl font-bold tracking-tight text-white">
                Built in the open on GitHub.
              </h2>
              <p className="mt-3 text-sm sm:text-base leading-relaxed text-[#a8a1c7]">
                Audit the Rust networking engine, inspect Android &amp; Windows code directly,
                verify SHA-256 release hashes, or open a pull request to make RustLink better for
                everyone.
              </p>
            </div>

            <div className="flex flex-wrap gap-3">
              <a
                href={SITE_CONFIG.repoUrl}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-2 rounded-xl bg-white px-5 py-3 text-sm font-semibold text-[#080810] transition hover:bg-[#e9e4ff]"
              >
                <Star className="h-4 w-4" />
                Star on GitHub
              </a>
              <a
                href={SITE_CONFIG.issuesUrl}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-2 rounded-xl border border-white/15 bg-white/5 px-5 py-3 text-sm font-semibold text-white transition hover:bg-white/10"
              >
                <GitFork className="h-4 w-4" />
                Contribute
              </a>
              <a
                href={SITE_CONFIG.repoUrl}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-2 rounded-xl border border-white/15 bg-white/5 px-5 py-3 text-sm font-semibold text-white transition hover:bg-white/10"
              >
                <GithubIcon className="h-4 w-4" />
                View Source
              </a>
            </div>
          </div>
        </motion.div>
      </div>
    </section>
  );
}
