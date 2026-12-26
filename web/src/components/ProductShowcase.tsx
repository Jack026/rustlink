import { AnimatePresence, motion } from 'framer-motion';
import {
  ArrowDownLeft,
  ArrowUpRight,
  CheckCircle2,
  FolderOpen,
  Home,
  Info,
  Laptop,
  Settings,
  Smartphone,
  Upload,
} from 'lucide-react';
import { useState } from 'react';
import { SITE_CONFIG } from '../config/site';
import { LogoMark } from './LogoMark';

type WinTab = 'home' | 'transfers' | 'settings';
type AndroidTab = 'home' | 'files';

const SAMPLE_TRANSFERS = [
  { tag: 'IMG', name: 'Trip_Photo_1024.jpg', meta: 'Completed · 2.4 MB', color: 'bg-blue-600' },
  { tag: 'ZIP', name: 'Project_Source.zip', meta: 'Completed · 85 MB', color: 'bg-amber-600' },
  { tag: 'MP3', name: 'Audio_Sample.mp3', meta: 'Completed · 6.8 MB', color: 'bg-violet-600' },
];

export function ProductShowcase() {
  const [winTab, setWinTab] = useState<WinTab>('home');
  const [phoneTab, setPhoneTab] = useState<AndroidTab>('home');

  return (
    <section id="showcase" className="relative py-24 sm:py-32">
      <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          whileInView={{ opacity: 1, y: 0 }}
          viewport={{ once: true, amount: 0.25 }}
          transition={{ duration: 0.5 }}
          className="mx-auto max-w-3xl text-center"
        >
          <span className="inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs font-medium text-[#c4b5fd]">
            Interactive UI preview · Matches real {SITE_CONFIG.version} apps
          </span>
          <h2 className="mt-5 text-3xl sm:text-5xl font-bold tracking-tight text-white">
            Everything you need. <span className="text-gradient-purple">Nothing you don&apos;t.</span>
          </h2>
          <p className="mt-4 text-base sm:text-lg text-[#a8a1c7]">
            Explore clean native layouts designed for effortless everyday sharing on both Windows
            desktops and Android phones. Click the tabs inside each mockup to preview real views.
          </p>
        </motion.div>

        <div className="mt-14 grid grid-cols-1 lg:grid-cols-12 gap-8 items-center">
          {/* Windows App Interactive Mockup */}
          <motion.div
            initial={{ opacity: 0, y: 26 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 0.2 }}
            transition={{ duration: 0.55 }}
            className="lg:col-span-8"
          >
            <div className="overflow-hidden rounded-2xl border border-white/12 bg-[#0c0a16] shadow-[0_30px_90px_rgba(0,0,0,0.65),0_0_50px_rgba(136,85,255,0.12)]">
              {/* Window Titlebar */}
              <div className="flex items-center justify-between border-b border-white/[0.07] bg-[#110f1f] px-4 py-2.5 text-xs text-white/60">
                <span className="inline-flex items-center gap-2 font-medium text-white/80">
                  <Laptop className="h-3.5 w-3.5 text-[#a78bfa]" />
                  RustLink for Windows — Interactive Preview
                </span>
                <div className="flex items-center gap-2">
                  <span className="h-2.5 w-2.5 rounded-full bg-white/15" />
                  <span className="h-2.5 w-2.5 rounded-full bg-white/15" />
                  <span className="h-2.5 w-2.5 rounded-full bg-white/25" />
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-[164px_1fr] min-h-[410px]">
                {/* Sidebar */}
                <div className="flex sm:flex-col gap-1 border-b sm:border-b-0 sm:border-r border-white/[0.07] bg-[#0e0c18] p-3">
                  <div className="hidden sm:flex items-center gap-2 px-2 pb-4 pt-1">
                    <LogoMark size={26} animate={false} />
                    <span className="text-sm font-bold text-white">RustLink</span>
                  </div>
                  {[
                    { id: 'home' as const, label: 'Home', icon: Home },
                    { id: 'transfers' as const, label: 'Transfers', icon: FolderOpen },
                    { id: 'settings' as const, label: 'Settings', icon: Settings },
                  ].map((item) => {
                    const Icon = item.icon;
                    const active = winTab === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => setWinTab(item.id)}
                        className={`flex items-center gap-2.5 rounded-xl px-3 py-2 text-xs sm:text-sm font-medium transition ${
                          active
                            ? 'bg-[#8855FF] text-white shadow-[0_0_20px_rgba(136,85,255,0.4)]'
                            : 'text-[#9d96bc] hover:bg-white/5 hover:text-white'
                        }`}
                      >
                        <Icon className="h-4 w-4" />
                        {item.label}
                      </button>
                    );
                  })}
                  <div className="hidden sm:flex mt-auto items-center gap-2 px-2 pt-4 text-[11px] text-[#7c759a]">
                    <Info className="h-3.5 w-3.5" />
                    <span>{SITE_CONFIG.version}</span>
                  </div>
                </div>

                {/* Main Pane */}
                <div className="p-5">
                  <AnimatePresence mode="wait">
                    {winTab === 'home' && (
                      <motion.div
                        key="win-home"
                        initial={{ opacity: 0, y: 8 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, y: -8 }}
                        transition={{ duration: 0.2 }}
                        className="space-y-4"
                      >
                        <div className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#151226] px-4 py-3">
                          <div className="flex items-center gap-3">
                            <span className="h-2.5 w-2.5 rounded-full bg-[#22c55e] shadow-[0_0_8px_#22c55e]" />
                            <div>
                              <div className="text-sm font-semibold text-white">Connected</div>
                              <div className="text-xs text-[#9e96bf]">Sample Android Device</div>
                            </div>
                          </div>
                          <span className="rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs font-medium text-white/80">
                            Nearby
                          </span>
                        </div>

                        <div className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-[#8855FF]/60 bg-[#8855FF]/[0.06] py-8 px-4 text-center">
                          <div className="flex h-12 w-12 items-center justify-center rounded-full bg-[#8855FF] text-white shadow-[0_0_24px_rgba(136,85,255,0.45)]">
                            <Upload className="h-5 w-5" />
                          </div>
                          <div className="mt-3 text-sm font-semibold text-white">
                            Drag &amp; Drop Files Here
                          </div>
                          <div className="mt-1 text-xs text-[#a39bc4]">
                            or <span className="text-[#c4b5fd] underline">Browse Files</span> &amp; folders
                          </div>
                        </div>

                        <div>
                          <div className="mb-2 flex items-center justify-between text-xs">
                            <span className="font-semibold text-white/90">Recent Transfers</span>
                            <span className="text-[#9e96bf]">Sample preview</span>
                          </div>
                          <div className="space-y-2">
                            {SAMPLE_TRANSFERS.map((item) => (
                              <div
                                key={item.name}
                                className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#141122] px-3 py-2.5"
                              >
                                <div className="flex items-center gap-3 min-w-0">
                                  <span
                                    className={`inline-flex h-8 w-10 shrink-0 items-center justify-center rounded-lg ${item.color} text-[10px] font-bold text-white`}
                                  >
                                    {item.tag}
                                  </span>
                                  <div className="min-w-0">
                                    <div className="truncate text-xs font-semibold text-white">
                                      {item.name}
                                    </div>
                                    <div className="text-[11px] text-[#22c55e]">{item.meta}</div>
                                  </div>
                                </div>
                                <CheckCircle2 className="h-4 w-4 shrink-0 text-[#22c55e]" />
                              </div>
                            ))}
                          </div>
                        </div>
                      </motion.div>
                    )}

                    {winTab === 'transfers' && (
                      <motion.div
                        key="win-transfers"
                        initial={{ opacity: 0, y: 8 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, y: -8 }}
                        transition={{ duration: 0.2 }}
                        className="space-y-4"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <h3 className="text-sm font-semibold text-white">Batch Queue (3 items)</h3>
                          <span className="inline-flex items-center gap-1.5 rounded-full border border-[#22c55e]/30 bg-[#22c55e]/10 px-2.5 py-0.5 font-mono text-[10px] font-semibold text-[#86efac]">
                            4-Stream TLS 1.3 · BLAKE3 OK
                          </span>
                        </div>
                        <div className="rounded-xl border border-white/[0.08] bg-[#141122] p-4">
                          <div className="flex items-center justify-between text-xs text-white/85">
                            <span>Transferring batch · 2 / 3 complete</span>
                            <span className="font-mono text-[#c4b5fd]">78%</span>
                          </div>
                          <div className="mt-2 h-2 overflow-hidden rounded-full bg-white/10">
                            <div className="h-full w-[78%] rounded-full bg-gradient-to-r from-[#8855FF] to-[#5b8cff]" />
                          </div>
                        </div>
                        <div className="space-y-2.5">
                          {SAMPLE_TRANSFERS.map((item) => (
                            <div
                              key={item.name}
                              className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#141122] px-3 py-2.5"
                            >
                              <div className="flex items-center gap-3">
                                <span
                                  className={`inline-flex h-8 w-10 items-center justify-center rounded-lg ${item.color} text-[10px] font-bold text-white`}
                                >
                                  {item.tag}
                                </span>
                                <div>
                                  <div className="text-xs font-semibold text-white">{item.name}</div>
                                  <div className="text-[11px] text-[#9e96bf]">{item.meta}</div>
                                </div>
                              </div>
                              <span className="text-[11px] text-[#22c55e]">Ready</span>
                            </div>
                          ))}
                        </div>
                      </motion.div>
                    )}

                    {winTab === 'settings' && (
                      <motion.div
                        key="win-settings"
                        initial={{ opacity: 0, y: 8 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, y: -8 }}
                        transition={{ duration: 0.2 }}
                        className="space-y-2.5"
                      >
                        {[
                          { t: 'Downloads Folder', s: 'Downloads\\Received' },
                          { t: 'Duplicate Filenames', s: 'Keep Both (never silently overwrites)' },
                          { t: 'Auto-accept Transfers', s: 'OFF by default (asks once per batch)' },
                          { t: 'Browser Share (No App)', s: 'OFF by default (128-bit URL token)' },
                          { t: 'Local Ports', s: 'PC 45317 · Android 45319 · Discovery 45318' },
                        ].map((row) => (
                          <div
                            key={row.t}
                            className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#141122] px-4 py-3"
                          >
                            <div>
                              <div className="text-xs font-semibold text-white">{row.t}</div>
                              <div className="text-[11px] text-[#9e96bf]">{row.s}</div>
                            </div>
                            <span className="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] text-white/80">
                              Configure
                            </span>
                          </div>
                        ))}
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
              </div>
            </div>
          </motion.div>

          {/* Android Phone Interactive Mockup */}
          <motion.div
            initial={{ opacity: 0, y: 26 }}
            whileInView={{ opacity: 1, y: 0 }}
            viewport={{ once: true, amount: 0.2 }}
            transition={{ duration: 0.55, delay: 0.1 }}
            className="lg:col-span-4 flex justify-center"
          >
            <div className="w-[300px] rounded-[36px] border-[3px] border-white/15 bg-[#0b0914] p-2.5 shadow-[0_30px_90px_rgba(0,0,0,0.7),0_0_50px_rgba(136,85,255,0.16)]">
              <div className="overflow-hidden rounded-[28px] bg-[#090810]">
                <div className="flex items-center justify-between px-5 pt-3 pb-2 text-[10px] text-white/60">
                  <span className="inline-flex items-center gap-1">
                    <Smartphone className="h-3 w-3 text-[#a78bfa]" />
                    Android Preview
                  </span>
                  <div className="h-4 w-16 rounded-full bg-black" />
                  <span>{SITE_CONFIG.version}</span>
                </div>

                <div className="flex items-center justify-between px-4 py-2">
                  <div className="flex items-center gap-2">
                    <LogoMark size={26} animate={false} />
                    <span className="text-base font-bold text-white">RustLink</span>
                  </div>
                  <Settings className="h-4 w-4 text-white/60" />
                </div>

                <div className="min-h-[345px] px-4 py-2">
                  {phoneTab === 'home' ? (
                    <div className="space-y-3">
                      <div className="rounded-2xl border border-white/[0.08] bg-[#141124] p-3.5">
                        <div className="flex items-center gap-2 text-xs font-semibold text-white">
                          <span className="h-2 w-2 rounded-full bg-[#22c55e] shadow-[0_0_8px_#22c55e]" />
                          Connected
                        </div>
                        <div className="mt-1 text-[11px] text-[#a098c0]">Windows PC · Same Wi-Fi</div>
                      </div>

                      <div className="grid grid-cols-2 gap-2.5">
                        <div className="flex flex-col items-center justify-center rounded-2xl border border-[#8855FF]/30 bg-[#17132a] py-5 text-center">
                          <ArrowDownLeft className="h-5 w-5 text-[#a78bfa]" />
                          <span className="mt-2 text-xs font-semibold text-white">Receive Files</span>
                        </div>
                        <div className="flex flex-col items-center justify-center rounded-2xl border border-[#8855FF]/30 bg-[#17132a] py-5 text-center">
                          <ArrowUpRight className="h-5 w-5 text-[#a78bfa]" />
                          <span className="mt-2 text-xs font-semibold text-white">Send Files</span>
                        </div>
                      </div>

                      <div className="pt-1">
                        <div className="mb-2 text-[11px] font-semibold text-white/85">
                          Recent Activity
                        </div>
                        <div className="space-y-2">
                          {SAMPLE_TRANSFERS.slice(0, 3).map((item) => (
                            <div
                              key={item.name}
                              className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#141122] px-2.5 py-2"
                            >
                              <div className="flex items-center gap-2 min-w-0">
                                <span
                                  className={`inline-flex h-6 w-8 shrink-0 items-center justify-center rounded-md ${item.color} text-[9px] font-bold text-white`}
                                >
                                  {item.tag}
                                </span>
                                <div className="min-w-0">
                                  <div className="truncate text-[11px] font-semibold text-white">
                                    {item.name}
                                  </div>
                                  <div className="text-[10px] text-[#22c55e]">{item.meta}</div>
                                </div>
                              </div>
                              <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[#22c55e]" />
                            </div>
                          ))}
                        </div>
                      </div>
                    </div>
                  ) : (
                    <div className="space-y-2.5 pt-2">
                      <div className="text-xs font-semibold text-white">Queued Folder Batch</div>
                      {['Vacation/IMG_01.jpg', 'Vacation/IMG_02.jpg', 'Notes/Itinerary.pdf'].map(
                        (p) => (
                          <div
                            key={p}
                            className="flex items-center justify-between rounded-xl border border-white/[0.06] bg-[#141122] px-3 py-2.5 text-[11px]"
                          >
                            <span className="truncate text-white/90">{p}</span>
                            <span className="text-[#a78bfa]">Ready</span>
                          </div>
                        ),
                      )}
                      <div className="rounded-xl bg-[#8855FF] py-2.5 text-center text-xs font-semibold text-white">
                        Send Batch to PC
                      </div>
                    </div>
                  )}
                </div>

                {/* Bottom Phone Tabs */}
                <div className="grid grid-cols-2 border-t border-white/[0.07] bg-[#0e0c1a] py-2.5 text-xs">
                  <button
                    type="button"
                    onClick={() => setPhoneTab('home')}
                    className={`font-semibold transition ${
                      phoneTab === 'home' ? 'text-[#a78bfa]' : 'text-[#7c759a]'
                    }`}
                  >
                    Home
                  </button>
                  <button
                    type="button"
                    onClick={() => setPhoneTab('files')}
                    className={`font-semibold transition ${
                      phoneTab === 'files' ? 'text-[#a78bfa]' : 'text-[#7c759a]'
                    }`}
                  >
                    Files
                  </button>
                </div>
              </div>
            </div>
          </motion.div>
        </div>

        <p className="mt-8 text-center text-xs text-[#7d769b]">
          Visual preview showing sample items for illustration. Core layouts match RustLink{' '}
          {SITE_CONFIG.version}; inspect the real source code anytime on GitHub.
        </p>
      </div>
    </section>
  );
}
