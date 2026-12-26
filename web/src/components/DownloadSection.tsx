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
import { GithubIcon } from './GithubIcon';
import { useState } from 'react';
import { getAssetDownloadUrl, SITE_CONFIG } from '../config/site';
import { TiltCard } from './TiltCard';

interface DownloadSectionProps {
  onDownload: (label: string, url: string) => void;
}

export function DownloadSection({ onDownload }: DownloadSectionProps) {
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const copyText = async (id: string, value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedId(id);
      window.setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 1800);
    } catch {
      const el = document.getElementById(`hash-${id}`);
      if (el) {
        const range = document.createRange();
        range.selectNodeContents(el);
        const sel = window.getSelection();
        sel?.removeAllRanges();
        sel?.addRange(range);
      }
      setCopiedId(`${id}-sel`);
      window.setTimeout(() => setCopiedId((prev) => (prev === `${id}-sel` ? null : prev)), 2400);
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

  const cliSnippet = `rustlink-cli.exe send 192.168.1.25:45317 photo.jpg TripFolder --tcp`;

  return (
    <section id="download" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 0.25 }}
          transition={{ duration: 0.5 }}
          className="mx-auto max-w-3xl text-center"
        >
          <span className="inline-flex items-center gap-2 rounded-full border border-[#22c55e]/30 bg-[#22c55e]/10 px-3 py-1 text-xs font-semibold text-[#86efac]">
            {SITE_CONFIG.version} · Always free to download
          </span>
          <h2 className="mt-4 text-3xl sm:text-5xl font-bold tracking-tight text-white">
            Good software should be{' '}
            <span className="text-gradient-purple">accessible to everyone.</span>
          </h2>
          <p className="mt-4 text-base sm:text-lg text-[#a8a1c7]">
            RustLink is free to download. No mandatory subscription. No payment required.
          </p>
        </motion.div>

        <div className="mt-14 grid grid-cols-1 lg:grid-cols-3 gap-6">
          {primaryCards.map((card) => {
            const Icon = card.icon;
            return (
              <TiltCard key={card.id} className="flex flex-col p-6">
                <div className="flex items-center gap-3">
                  <div className={`inline-flex h-12 w-12 items-center justify-center rounded-xl border ${card.ring} ${card.accent}`}>
                    <Icon className="h-6 w-6" />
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
                          <span className="font-mono text-[11px] text-[#c4b5fd]">{asset.size}</span>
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
                            onClick={() => copyText(asset.id, asset.sha256)}
                            aria-label={`Copy SHA-256 checksum for ${asset.filename}`}
                            className="shrink-0 inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium text-[#c4b5fd] hover:bg-white/10"
                          >
                            {isCopied ? (
                              <>
                                <Check className="h-3 w-3 text-[#22c55e]" />
                                Copied
                              </>
                            ) : isSelected ? (
                              'Ctrl+C'
                            ) : (
                              <>
                                <Copy className="h-3 w-3" />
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
                          <Download className="h-4 w-4" />
                          Download for {card.id === 'win' ? 'Windows' : 'Android'}
                        </button>
                      </div>
                    );
                  })}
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
                  GITHUB
                </div>
                <h3 className="text-lg font-bold text-white">Source &amp; Releases</h3>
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
                <ExternalLink className="h-4 w-4 text-[#a78bfa]" />
              </a>
              <a
                href={SITE_CONFIG.releasesUrl}
                target="_blank"
                rel="noreferrer"
                className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 px-4 py-3 text-sm font-medium text-white transition hover:border-[#8855FF]/50"
              >
                <span>View all releases</span>
                <ExternalLink className="h-4 w-4 text-[#a78bfa]" />
              </a>
              <a
                href={SITE_CONFIG.issuesUrl}
                target="_blank"
                rel="noreferrer"
                className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 px-4 py-3 text-sm font-medium text-white transition hover:border-[#8855FF]/50"
              >
                <span>Report issues &amp; contribute</span>
                <ExternalLink className="h-4 w-4 text-[#a78bfa]" />
              </a>
            </div>

            <div className="mt-5 rounded-xl border border-white/[0.08] bg-[#0b0a14]/80 p-3.5">
              <div className="mb-1.5 flex items-center justify-between text-[11px] text-[#c4b5fd]">
                <span className="inline-flex items-center gap-1.5 font-semibold">
                  <Terminal className="h-3.5 w-3.5" />
                  CLI Batch Quick-Start
                </span>
                <button
                  type="button"
                  onClick={() => copyText('cli', cliSnippet)}
                  className="hover:text-white"
                >
                  {copiedId === 'cli' ? 'Copied' : 'Copy'}
                </button>
              </div>
              <code
                id="hash-cli"
                className="block whitespace-pre-wrap break-words font-mono text-[11px] leading-relaxed text-[#9e96bf]"
              >
                {cliSnippet}
              </code>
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
                <Download className="h-4 w-4" />
                Download CLI ({SITE_CONFIG.assets.cli.size})
              </button>
            </div>
          </TiltCard>
        </div>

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
