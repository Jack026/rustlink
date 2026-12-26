import { motion } from 'framer-motion';
import { ExternalLink, Lock, ShieldCheck } from 'lucide-react';
import { SITE_CONFIG } from '../config/site';
import { DEFENSE_MATRIX_PILLS, SECURITY_LAYERS } from '../data/siteContent';

export function SecuritySection() {
  return (
    <section id="security" aria-labelledby="security-title" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 'some' }}
          transition={{ duration: 0.35 }}
          className="max-w-3xl"
        >
          <span className="inline-flex items-center gap-2 text-xs font-semibold uppercase tracking-[0.18em] text-[#a78bfa]">
            <ShieldCheck className="h-3.5 w-3.5 text-[#22c55e]" aria-hidden="true" />
            Security Model
          </span>
          <h2
            id="security-title"
            className="mt-3 text-3xl sm:text-5xl font-bold tracking-tight text-white"
          >
            Zero-trust by default on{' '}
            <span className="text-gradient-purple">every local network.</span>
          </h2>
          <p className="mt-4 text-sm sm:text-base leading-relaxed text-[#a8a1c7]">
            Every Wi-Fi neighbor is treated as untrusted until authenticated with pinned keys and
            approved explicitly. Zero cloud relays, zero telemetry, zero custom cryptography.
          </p>
        </motion.div>

        {/* Core 4 Invariant Rows */}
        <motion.div
          initial={{ opacity: 0, y: 22 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 'some' }}
          transition={{ duration: 0.38 }}
          className="mt-12 overflow-hidden rounded-3xl glass-card divide-y divide-white/[0.07]"
        >
          {SECURITY_LAYERS.map((layer) => {
            const isActive = layer.status === 'Active';
            return (
              <div
                key={layer.num}
                className="flex flex-col md:flex-row md:items-start gap-4 md:gap-6 px-5 sm:px-7 py-6 transition-colors hover:bg-white/[0.02]"
              >
                <div className="flex items-center justify-between md:block shrink-0">
                  <span className="inline-flex h-10 w-10 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/12 font-mono text-xs font-bold text-[#c4b5fd]">
                    {layer.num}
                  </span>
                  <span
                    className={`md:hidden inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[11px] font-semibold ${
                      isActive
                        ? 'border-[#22c55e]/35 bg-[#22c55e]/12 text-[#86efac]'
                        : 'border-[#8855FF]/35 bg-[#8855FF]/15 text-[#d8cbff]'
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        isActive ? 'bg-[#22c55e]' : 'bg-[#a78bfa]'
                      }`}
                    />
                    {layer.status}
                  </span>
                </div>

                <div className="flex-1 min-w-0">
                  <h3 className="text-base sm:text-lg font-bold text-white">{layer.title}</h3>
                  <p className="mt-1.5 text-sm leading-relaxed text-[#a8a1c7]">
                    {layer.description}
                  </p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    {layer.highlights.map((chip) => (
                      <span
                        key={chip}
                        className="rounded-lg border border-white/[0.08] bg-[#0b0a14]/80 px-2.5 py-1 font-mono text-[11px] text-[#c9c3e2]"
                      >
                        {chip}
                      </span>
                    ))}
                  </div>
                </div>

                <span
                  className={`hidden md:inline-flex shrink-0 items-center gap-1.5 rounded-full border px-3 py-1 font-mono text-[11px] font-semibold ${
                    isActive
                      ? 'border-[#22c55e]/35 bg-[#22c55e]/12 text-[#86efac]'
                      : 'border-[#8855FF]/35 bg-[#8855FF]/15 text-[#d8cbff]'
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      isActive ? 'bg-[#22c55e] shadow-[0_0_8px_#22c55e]' : 'bg-[#a78bfa]'
                    }`}
                  />
                  {layer.status}
                </span>
              </div>
            );
          })}
        </motion.div>

        {/* Additional Threat Matrix Mitigations */}
        <div className="mt-6 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
          {DEFENSE_MATRIX_PILLS.map((pill) => (
            <div
              key={pill.title}
              className="rounded-2xl border border-white/[0.08] bg-[#0e0c18]/80 px-4 py-4"
            >
              <div className="flex items-center gap-2 text-xs font-bold text-white">
                <Lock className="h-3.5 w-3.5 shrink-0 text-[#22c55e]" aria-hidden="true" />
                {pill.title}
              </div>
              <p className="mt-1.5 text-xs leading-relaxed text-[#9e96bf]">{pill.detail}</p>
            </div>
          ))}
        </div>

        <div className="mt-6 flex flex-wrap items-center justify-between gap-3 text-xs text-[#8f88b0]">
          <span>
            Development v0.6.0 artifacts are open source and checksum-verified via{' '}
            <code className="font-mono text-[#c4b5fd]">SHA256SUMS.txt</code>.
          </span>
          <div className="flex flex-wrap items-center gap-4">
            <a
              href={SITE_CONFIG.securityUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 font-medium text-[#c4b5fd] hover:text-white"
            >
              Read SECURITY.md
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
            </a>
            <a
              href={SITE_CONFIG.advisoriesUrl}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 font-medium text-[#c4b5fd] hover:text-white"
            >
              Report a vulnerability
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
            </a>
          </div>
        </div>
      </div>
    </section>
  );
}
