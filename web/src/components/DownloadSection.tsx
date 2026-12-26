import { motion } from 'framer-motion';
import {
  Check,
  Copy,
  Download,
  ExternalLink,
  Laptop,
  Smartphone,
  Terminal,
} from 'lucide-react';
import { useState, type KeyboardEvent } from 'react';
import { getAssetDownloadUrl, SITE_CONFIG } from '../config/site';
import { CLI_ORDER, CLI_SNIPPETS, type CliSnippetKey } from '../data/siteContent';
import { copyToClipboard } from '../utils/clipboard';
import { GithubIcon } from './GithubIcon';
import { TiltCard } from './TiltCard';

interface DownloadSectionProps {
  onDownload: (label: string, url: string) => void;
  onAnnounce: (msg: string) => void;
}

export function DownloadSection({ onDownload, onAnnounce }: DownloadSectionProps) {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [cliTab, setCliTab] = useState<CliSnippetKey>('batch');

  const activeSnippet = CLI_SNIPPETS[cliTab];

  const handleCopy = async (id: string, value: string, label: string) => {
    const ok = await copyToClipboard(value);
    if (ok) {
      setCopiedId(id);
      onAnnounce(`Copied ${label} to clipboard`);
      window.setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 2000);
      return;
    }

    const el = document.getElementById(`hash-${id}`);
    if (el && window.getSelection) {
      const range = document.createRange();
      range.selectNodeContents(el);
      const sel = window.getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
      setCopiedId(`${id}-sel`);
      onAnnounce('Text selected — press Ctrl+C');
      window.setTimeout(() => setCopiedId((prev) => (prev === `${id}-sel` ? null : prev)), 2400);
    } else {
      onAnnounce('Clipboard unavailable — please copy manually');
    }
  };

  const handleCliTabKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const idx = CLI_ORDER.indexOf(cliTab);
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      setCliTab(CLI_ORDER[(idx + 1) % CLI_ORDER.length]);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      setCliTab(CLI_ORDER[(idx - 1 + CLI_ORDER.length) % CLI_ORDER.length]);
    } else if (e.key === 'Home') {
      e.preventDefault();
      setCliTab(CLI_ORDER[0]);
    } else if (e.key === 'End') {
      e.preventDefault();
      setCliTab(CLI_ORDER[CLI_ORDER.length - 1]);
    }
  };

  const primaryCards = [
    {
      id: 'win',
      title: 'WINDOWS',
      subtitle: 'Desktop App & Installer',
      icon: Laptop,
      accent: 'text-[#60a5fa]',
      ring: 'border-blue-500/30 bg-blue-500/10',
      items: [SITE_CONFIG.assets.windowsPortable, SITE_CONFIG.assets.windowsInstaller],
      note: 'Windows 10 / 11 (x64). No administrator privileges required.',
    },
    {
      id: 'android',
      title: 'ANDROID',
      subtitle: 'Signed Mobile APK',
      icon: Smartphone,
      accent: 'text-[#22c55e]',
      ring: 'border-emerald-500/30 bg-emerald-500/10',
      items: [SITE_CONFIG.assets.androidApk],
      note: 'Android 10+ (API 29–34). Enable "Install unknown apps" for your browser/file manager to install the APK.',
    },
  ];

  return (
    <section id="download" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 'some' }}
          transition={{ duration: 0.35 }}
          className="mx-auto max-w-3xl text-center"
        >
          <span className="inline-flex items-center gap-2 rounded-full border border-[#22c55e]/30 bg-[#22c55e]/10 px-3 py-1 font-mono text-xs font-semibold text-[#86efac]">
            {SITE_CONFIG.version} · Always free to download
          </span>
          <h2 className="mt-4 text-3xl sm:text-5xl font-bold tracking-tight text-white">
            Good software should be{' '}
            <span className="text-gradient-purple">accessible to everyone.</span>
          </h2>
          <p className="mt-4 text-base sm:text-lg text-[#a8a1c7]">
            Every binary is published directly on GitHub Releases with exact SHA-256 checksums you
            can verify locally before running.
          </p>
        </motion.div>

        <div className="mt-14 grid grid-cols-1 lg:grid-cols-3 gap-6">
          {primaryCards.map((card) => {
            const Icon = card.icon;
            return (
              <TiltCard key={card.id} className="flex flex-col p-6">
                <div className="flex items-center gap-3">
                  <div
                    className={`inline-flex h-12 w-12 items-center justify-center rounded-xl border ${card.ring} ${card.accent}`}
                  >
                    <Icon className="h-6 w-6" aria-hidden="true" />
                  </div>
                  <div>
                    <div className="font-mono text-xs font-bold tracking-wider text-[#a78bfa]">
                      {card.title}
                    </div>
                    <h3 className="text-lg font-bold text-white">{card.subtitle}</h3>
                  </div>
                </div>

                <p className="mt-4 text-xs leading-relaxed text-[#a8a1c7]">{card.note}</p>

                <div className="mt-5 flex-1 space-y-3">
                  {card.items.map((asset) => {
                    const url = getAssetDownloadUrl(asset.filename);
                    const isCopied = copiedId === asset.id;
                    const isSelected = copiedId === `${asset.id}-sel`;
                    return (
                      <div
                        key={asset.id}
                        className="rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 p-3.5"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-sm font-semibold text-white">{asset.label}</span>
                          <span className="font-mono text-[11px] text-[#c4b5fd] tabular-nums">
                            {asset.size}
                          </span>
                        </div>
                        <div className="mt-0.5 font-mono text-[11px] text-[#8d86ae]">
                          {asset.filename}
                        </div>

                        <div className="mt-2.5 flex items-center justify-between gap-2 rounded-lg border border-white/[0.06] bg-black/40 px-2.5 py-1.5">
                          <code
                            id={`hash-${asset.id}`}
                            className="truncate font-mono text-[10px] text-[#9e96bf]"
                            title={`SHA-256: ${asset.sha256}`}
                          >
                            SHA-256: {asset.sha256}
                          </code>
                          <button
                            type="button"
                            onClick={() =>
                              handleCopy(asset.id, asset.sha256, `SHA-256 for ${asset.filename}`)
                            }
                            aria-label={`Copy SHA-256 checksum for ${asset.filename}`}
                            className="shrink-0 inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium text-[#c4b5fd] hover:bg-white/10"
                          >
                            {isCopied ? (
                              <>
                                <Check className="h-3 w-3 text-[#22c55e]" aria-hidden="true" />
                                Copied
                              </>
                            ) : isSelected ? (
                              'Ctrl+C'
                            ) : (
                              <>
                                <Copy className="h-3 w-3" aria-hidden="true" />
                                Copy
                              </>
                            )}
                          </button>
                        </div>

                        <button
                          type="button"
                          onClick={() => onDownload(asset.label, url)}
                          className="mt-3 inline-flex w-full items-center justify-center gap-2 rounded-xl bg-[#8855FF] px-4 py-2.5 text-sm font-semibold text-white transition hover:bg-[#996bff]"
                        >
                          <Download className="h-4 w-4" aria-hidden="true" />
                          Download for {card.id === 'win' ? 'Windows' : 'Android'}
                        </button>
                      </div>
                    );
                  })}

                  {card.id === 'android' && (
                    <div className="rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 p-3.5">
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-sm font-semibold text-white">
                          Browser Share (No App)
                        </span>
                        <span className="rounded-full border border-[#8855FF]/35 bg-[#8855FF]/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-[#d8cbff]">
                          Opt-In
                        </span>
                      </div>
                      <p className="mt-1.5 text-[11px] leading-relaxed text-[#9e96bf]">
                        Need to share with an iPhone or guest device? Toggle{' '}
                        <strong className="text-[#e2daff]">Use Phone Camera</strong> in Windows for
                        a temporary 128-bit local token URL with batch upload and streaming{' '}
                        <span className="font-mono text-[#c4b5fd]">PKZIP/ZIP64</span>.
                      </p>
                      <div className="mt-2.5 flex flex-wrap gap-1.5 font-mono text-[10px] text-[#86efac]">
                        <span className="rounded-md border border-[#22c55e]/25 bg-[#22c55e]/10 px-2 py-0.5">
                          No root
                        </span>
                        <span className="rounded-md border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 text-[#c4b5fd]">
                          RLP2/RLP3 TLS 1.3
                        </span>
                        <span className="rounded-md border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 text-[#c4b5fd]">
                          15-min TTL
                        </span>
                      </div>
                    </div>
                  )}
                </div>
              </TiltCard>
            );
          })}

          {/* GitHub & CLI Card */}
          <TiltCard className="flex flex-col p-6">
            <div className="flex items-center gap-3">
              <div className="inline-flex h-12 w-12 items-center justify-center rounded-xl border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                <GithubIcon className="h-6 w-6" />
              </div>
              <div>
                <div className="font-mono text-xs font-bold tracking-wider text-[#a78bfa]">
                  GITHUB &amp; CLI
                </div>
                <h3 className="text-lg font-bold text-white">Source, Releases &amp; Tool</h3>
              </div>
            </div>

            <p className="mt-4 text-xs leading-relaxed text-[#a8a1c7]">
              All official binaries and SHA-256 checksums are published transparently through GitHub
              Releases. Built in Rust under {SITE_CONFIG.license}.
            </p>

            <div className="mt-5 space-y-2.5">
              <a
                href={SITE_CONFIG.repoUrl}
                target="_blank"
                rel="noreferrer"
                className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 px-4 py-3 text-sm font-medium text-white transition hover:border-[#8855FF]/50"
              >
                <span>Explore source code</span>
                <ExternalLink className="h-4 w-4 text-[#a78bfa]" aria-hidden="true" />
              </a>
              <a
                href={SITE_CONFIG.benchmarksUrl}
                target="_blank"
                rel="noreferrer"
                className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 px-4 py-3 text-sm font-medium text-white transition hover:border-[#8855FF]/50"
              >
                <span>View BENCHMARKS.md</span>
                <ExternalLink className="h-4 w-4 text-[#a78bfa]" aria-hidden="true" />
              </a>
              <a
                href={SITE_CONFIG.securityUrl}
                target="_blank"
                rel="noreferrer"
                className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 px-4 py-3 text-sm font-medium text-white transition hover:border-[#8855FF]/50"
              >
                <span>Inspect SECURITY.md</span>
                <ExternalLink className="h-4 w-4 text-[#a78bfa]" aria-hidden="true" />
              </a>
            </div>

            <div className="mt-5 rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 p-3.5">
              <div className="flex items-center justify-between gap-2">
                <span className="text-sm font-semibold text-white">
                  {SITE_CONFIG.assets.cli.label}
                </span>
                <span className="font-mono text-[11px] text-[#c4b5fd] tabular-nums">
                  {SITE_CONFIG.assets.cli.size}
                </span>
              </div>
              <div className="mt-0.5 font-mono text-[11px] text-[#8d86ae]">
                {SITE_CONFIG.assets.cli.filename}
              </div>
              <div className="mt-2.5 flex items-center justify-between gap-2 rounded-lg border border-white/[0.06] bg-black/40 px-2.5 py-1.5">
                <code
                  id="hash-cli-bin"
                  className="truncate font-mono text-[10px] text-[#9e96bf]"
                  title={`SHA-256: ${SITE_CONFIG.assets.cli.sha256}`}
                >
                  SHA-256: {SITE_CONFIG.assets.cli.sha256}
                </code>
                <button
                  type="button"
                  onClick={() =>
                    handleCopy(
                      'cli-bin',
                      SITE_CONFIG.assets.cli.sha256,
                      `SHA-256 for ${SITE_CONFIG.assets.cli.filename}`,
                    )
                  }
                  aria-label={`Copy SHA-256 checksum for ${SITE_CONFIG.assets.cli.filename}`}
                  className="shrink-0 inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium text-[#c4b5fd] hover:bg-white/10"
                >
                  {copiedId === 'cli-bin' ? (
                    <>
                      <Check className="h-3 w-3 text-[#22c55e]" aria-hidden="true" />
                      Copied
                    </>
                  ) : copiedId === 'cli-bin-sel' ? (
                    'Ctrl+C'
                  ) : (
                    <>
                      <Copy className="h-3 w-3" aria-hidden="true" />
                      Copy
                    </>
                  )}
                </button>
              </div>
            </div>

            <div className="mt-auto pt-4">
              <button
                type="button"
                onClick={() =>
                  onDownload(
                    SITE_CONFIG.assets.cli.label,
                    getAssetDownloadUrl(SITE_CONFIG.assets.cli.filename),
                  )
                }
                className="inline-flex w-full items-center justify-center gap-2 rounded-xl border border-white/15 bg-white/5 px-4 py-2.5 text-sm font-semibold text-white transition hover:bg-white/10"
              >
                <Download className="h-4 w-4" aria-hidden="true" />
                Download CLI ({SITE_CONFIG.assets.cli.size})
              </button>
            </div>
          </TiltCard>
        </div>

        {/* Full-Width Tabbed CLI Quick-Start Card */}
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 'some' }}
          transition={{ duration: 0.35 }}
          className="mt-8 overflow-hidden rounded-3xl glass-card border-white/[0.1]"
        >
          <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 border-b border-white/[0.07] bg-[#110e1f]/80 px-5 sm:px-6 py-4">
            <div className="flex items-center gap-2.5">
              <span className="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-[#8855FF]/35 bg-[#8855FF]/15 text-[#c4b5fd]">
                <Terminal className="h-4 w-4" aria-hidden="true" />
              </span>
              <div>
                <div className="text-sm font-bold text-white">CLI Quick-Start</div>
                <div className="font-mono text-[11px] text-[#9e96bf]">
                  {SITE_CONFIG.assets.cli.filename}
                </div>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              <div
                role="tablist"
                aria-label="CLI command examples"
                onKeyDown={handleCliTabKeyDown}
                className="inline-flex rounded-xl border border-white/10 bg-[#090812]/90 p-1"
              >
                {CLI_ORDER.map((key) => {
                  const snippet = CLI_SNIPPETS[key];
                  const active = cliTab === key;
                  return (
                    <button
                      key={key}
                      type="button"
                      role="tab"
                      id={`cli-tab-${key}`}
                      aria-selected={active}
                      aria-controls="cli-panel"
                      tabIndex={active ? 0 : -1}
                      onClick={() => setCliTab(key)}
                      className={`relative rounded-lg px-3 py-1.5 text-xs font-semibold transition whitespace-nowrap ${
                        active ? 'text-white' : 'text-[#9e96bf] hover:text-white'
                      }`}
                    >
                      {active && (
                        <motion.span
                          layoutId="cli-tab-bg"
                          transition={{ type: 'spring', stiffness: 420, damping: 32 }}
                          className="absolute inset-0 rounded-lg border border-[#8855FF]/55 bg-[#8855FF]/30"
                        />
                      )}
                      <span className="relative z-10">{snippet.label}</span>
                    </button>
                  );
                })}
              </div>

              <button
                type="button"
                onClick={() =>
                  handleCopy('cli-snippet', activeSnippet.raw, `${activeSnippet.label} commands`)
                }
                aria-label={`Copy all ${activeSnippet.label} CLI commands`}
                className="inline-flex items-center gap-1.5 rounded-xl border border-white/15 bg-white/5 px-3.5 py-2 text-xs font-semibold text-white transition hover:bg-white/10"
              >
                {copiedId === 'cli-snippet' ? (
                  <>
                    <Check className="h-3.5 w-3.5 text-[#22c55e]" aria-hidden="true" />
                    Copied!
                  </>
                ) : copiedId === 'cli-snippet-sel' ? (
                  'Press Ctrl+C'
                ) : (
                  <>
                    <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                    Copy all
                  </>
                )}
              </button>
            </div>
          </div>

          <div
            id="cli-panel"
            role="tabpanel"
            aria-labelledby={`cli-tab-${cliTab}`}
            className="overflow-x-auto bg-[#07060d]/90 px-5 sm:px-6 py-5"
          >
            <pre className="font-mono text-xs sm:text-[13px] leading-relaxed">
              <code id="hash-cli-snippet">
                {activeSnippet.lines.map((line, idx) => (
                  <span key={`${cliTab}-${idx}`} className="block">
                    {line.type === 'comment' && (
                      <span className="text-[#8078a6]">{line.text}</span>
                    )}
                    {line.type === 'cmd' && (
                      <>
                        <span className="font-semibold text-[#c4b5fd]">{line.bin}</span>
                        <span className="text-[#f1edff]">{line.args}</span>
                      </>
                    )}
                    {line.type === 'blank' && '\u00A0'}
                  </span>
                ))}
              </code>
            </pre>
          </div>
        </motion.div>

        {!SITE_CONFIG.useDirectAssetLinks && (
          <p className="mt-6 text-center text-xs text-[#8e86b0]">
            Download buttons open the official{' '}
            <a
              href={SITE_CONFIG.releasesUrl}
              target="_blank"
              rel="noreferrer"
              className="text-[#c4b5fd] underline hover:text-white"
            >
              GitHub Releases page
            </a>{' '}
            so you always receive the authentic, verified asset list.
          </p>
        )}
      </div>
    </section>
  );
}
