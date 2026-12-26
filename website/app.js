'use strict';

(function () {
  const prefersReducedMotion = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  /* ----------------------------------------------------------
   * 1. Sticky header scroll state
   * ---------------------------------------------------------- */
  const header = document.querySelector('.site-header');
  if (header) {
    const updateHeader = () => {
      header.classList.toggle('is-scrolled', window.scrollY > 12);
    };
    updateHeader();
    window.addEventListener('scroll', updateHeader, { passive: true });
  }

  /* ----------------------------------------------------------
   * 2. Mobile responsive menu drawer
   * ---------------------------------------------------------- */
  const navToggle = document.getElementById('navToggle');
  const mobileDrawer = document.getElementById('mobileDrawer');
  const drawerScrim = document.getElementById('drawerScrim');

  if (navToggle && mobileDrawer) {
    const setDrawer = (open) => {
      navToggle.setAttribute('aria-expanded', String(open));
      navToggle.setAttribute('aria-label', open ? 'Close menu' : 'Open menu');
      mobileDrawer.hidden = !open;
      if (drawerScrim) drawerScrim.hidden = !open;
    };

    navToggle.addEventListener('click', () => {
      const isOpen = navToggle.getAttribute('aria-expanded') === 'true';
      setDrawer(!isOpen);
    });

    if (drawerScrim) {
      drawerScrim.addEventListener('click', () => setDrawer(false));
    }

    mobileDrawer.querySelectorAll('a').forEach((link) => {
      link.addEventListener('click', () => setDrawer(false));
    });

    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && navToggle.getAttribute('aria-expanded') === 'true') {
        setDrawer(false);
        navToggle.focus();
      }
    });

    window.addEventListener('resize', () => {
      if (window.innerWidth > 860 && navToggle.getAttribute('aria-expanded') === 'true') {
        setDrawer(false);
      }
    });
  }

  /* ----------------------------------------------------------
   * 3. Active navigation link tracking
   * ---------------------------------------------------------- */
  const navLinks = Array.from(document.querySelectorAll('.nav-links a[href^="#"]'));
  const observedSections = navLinks
    .map((link) => document.querySelector(link.getAttribute('href')))
    .filter(Boolean);

  if (observedSections.length && 'IntersectionObserver' in window) {
    const navObserver = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          const id = '#' + entry.target.id;
          navLinks.forEach((link) => {
            link.classList.toggle('is-active', link.getAttribute('href') === id);
          });
        });
      },
      { rootMargin: '-40% 0px -50% 0px', threshold: 0 }
    );
    observedSections.forEach((sec) => navObserver.observe(sec));
  }

  /* ----------------------------------------------------------
   * 4. Scroll-reveal animations (graceful fallback)
   * ---------------------------------------------------------- */
  const revealEls = Array.from(document.querySelectorAll('[data-reveal]'));
  if (prefersReducedMotion || !('IntersectionObserver' in window)) {
    revealEls.forEach((el) => el.classList.add('is-visible'));
  } else {
    const revealObserver = new IntersectionObserver(
      (entries, observer) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          entry.target.classList.add('is-visible');
          observer.unobserve(entry.target);
        });
      },
      { rootMargin: '0px 0px -8% 0px', threshold: 0.08 }
    );
    revealEls.forEach((el) => revealObserver.observe(el));
  }

  /* ----------------------------------------------------------
   * 5. Interactive Speed Comparison Chart (real BENCHMARKS.md data)
   * ---------------------------------------------------------- */
  const BENCH_DATA = {
    disk: {
      heading: '256 MiB Incompressible Loopback',
      subtitle: 'Disk-to-disk · TLS 1.3 AES-128-GCM · BLAKE3 verified',
      max: 748.5,
      bars: [
        { name: 'Earlier Baseline QUIC', value: 94.0, unit: 'MiB/s', tone: 'muted' },
        { name: 'Earlier Baseline TCP+TLS 1.3', value: 146.6, unit: 'MiB/s', tone: 'muted' },
        { name: 'v0.6.0 Tuned QUIC (Cubic)', value: 192.0, unit: 'MiB/s', tone: 'soft' },
        { name: 'v0.6.0 TCP+TLS 1.3 (1-Stream)', value: 737.8, unit: 'MiB/s', tone: 'primary' },
        { name: 'v0.6.0 4-Stream Striped TCP+TLS 1.3', value: 748.5, unit: 'MiB/s', tone: 'peak' }
      ]
    },
    ram: {
      heading: '128 MiB Hardware & Crypto Ceilings',
      subtitle: 'Measured via rustlink-cli.exe bench-profile --mb 128',
      max: 2844.4,
      bars: [
        { name: 'QUIC Cubic tuned (1-stream, RAM)', value: 155.3, unit: 'MiB/s', tone: 'muted' },
        { name: 'TCP+TLS 1.3 AES-128-GCM (1-stream, RAM)', value: 474.1, unit: 'MiB/s', tone: 'soft' },
        { name: 'Raw TCP Plaintext (1-stream, RAM)', value: 1084.7, unit: 'MiB/s', tone: 'muted' },
        { name: 'Raw Disk Write (OS cache)', value: 1122.8, unit: 'MiB/s', tone: 'primary' },
        { name: 'TCP+TLS 1.3 AES-128-GCM (4-stream, RAM)', value: 2064.5, unit: 'MiB/s', tone: 'peak' },
        { name: 'Raw BLAKE3 (1-thread, RAM)', value: 2844.4, unit: 'MiB/s', tone: 'green' }
      ]
    }
  };

  const chartBars = document.getElementById('chartBars');
  const chartHeading = document.getElementById('chartHeading');
  const chartSubtitle = document.getElementById('chartSubtitle');
  const datasetTabs = Array.from(document.querySelectorAll('[data-dataset]'));
  let chartVisible = false;

  const formatMiB = (num) => {
    return num.toLocaleString('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  };

  const renderChart = (key, mode) => {
    const data = BENCH_DATA[key];
    if (!data || !chartBars) return;

    if (chartHeading) chartHeading.textContent = data.heading;
    if (chartSubtitle) chartSubtitle.textContent = data.subtitle;

    chartBars.innerHTML = '';
    const fills = [];
    const startAtZero = (mode === 'initial-zero' || mode === 'animate') && !prefersReducedMotion;

    data.bars.forEach((item) => {
      const row = document.createElement('div');
      row.className = 'bar-row';

      const meta = document.createElement('div');
      meta.className = 'bar-meta';

      const name = document.createElement('span');
      name.className = 'bar-name';
      name.textContent = item.name;

      const value = document.createElement('span');
      value.className = 'bar-value mono';
      value.textContent = `${formatMiB(item.value)} ${item.unit}`;

      meta.append(name, value);

      const track = document.createElement('div');
      track.className = 'bar-track';

      const fill = document.createElement('div');
      fill.className = `bar-fill bar-fill--${item.tone}`;
      const targetWidth = `${Math.max(2, (item.value / data.max) * 100).toFixed(1)}%`;
      fill.dataset.targetWidth = targetWidth;
      fill.style.width = startAtZero ? '0%' : targetWidth;

      track.append(fill);
      row.append(meta, track);
      chartBars.append(row);
      fills.push(fill);
    });

    if (mode === 'animate' && !prefersReducedMotion) {
      requestAnimationFrame(() => {
        requestAnimationFrame(() => {
          fills.forEach((fill, idx) => {
            fill.style.transitionDelay = `${idx * 65}ms`;
            fill.style.width = fill.dataset.targetWidth;
          });
        });
      });
    }
  };

  datasetTabs.forEach((tab) => {
    tab.addEventListener('click', () => {
      const key = tab.dataset.dataset;
      datasetTabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle('is-active', active);
        t.setAttribute('aria-selected', String(active));
      });
      chartVisible = true;
      renderChart(key, 'animate');
    });
  });

  if (chartBars) {
    if (prefersReducedMotion || !('IntersectionObserver' in window)) {
      chartVisible = true;
      renderChart('disk', 'instant');
    } else {
      renderChart('disk', 'initial-zero');

      const chartObserver = new IntersectionObserver(
        (entries, observer) => {
          entries.forEach((entry) => {
            if (!entry.isIntersecting || chartVisible) return;
            chartVisible = true;
            chartBars.querySelectorAll('.bar-fill').forEach((fill, idx) => {
              fill.style.transitionDelay = `${idx * 70}ms`;
              fill.style.width = fill.dataset.targetWidth || '0%';
            });
            observer.unobserve(entry.target);
          });
        },
        { threshold: 0.2 }
      );
      chartObserver.observe(chartBars);
    }
  }

  /* ----------------------------------------------------------
   * 6. Copy to Clipboard (with offline file:// fallback)
   * ---------------------------------------------------------- */
  const liveRegion = document.getElementById('liveRegion');

  const announce = (msg) => {
    if (!liveRegion) return;
    liveRegion.textContent = '';
    requestAnimationFrame(() => {
      liveRegion.textContent = msg;
    });
  };

  const copyText = async (text) => {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (_) {
        // Fallback below
      }
    }
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.top = '-9999px';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    let ok = false;
    try {
      ok = document.execCommand('copy');
    } catch (_) {
      ok = false;
    }
    document.body.removeChild(ta);
    return ok;
  };

  const selectVisibleNode = (btn) => {
    const checksumEl = btn.closest('.checksum-box')?.querySelector('.checksum-hash');
    const target = checksumEl || (btn.id === 'copyCliBtn' ? document.getElementById('cliSnippet') : null);
    if (!target || !window.getSelection) return false;
    try {
      const range = document.createRange();
      range.selectNodeContents(target);
      const sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
      return true;
    } catch (_) {
      return false;
    }
  };

  const copyTimers = new WeakMap();

  document.querySelectorAll('.copy-btn').forEach((btn) => {
    const label = btn.querySelector('.copy-text');
    const defaultLabel = btn.dataset.defaultLabel || (label ? label.textContent : 'Copy');

    btn.addEventListener('click', async () => {
      const value = btn.dataset.copy || '';
      if (!value) return;
      const ok = await copyText(value);

      if (copyTimers.has(btn)) {
        clearTimeout(copyTimers.get(btn));
      }

      if (ok) {
        btn.classList.add('is-copied');
        if (label) label.textContent = 'Copied!';
        announce('Copied to clipboard');
      } else if (selectVisibleNode(btn)) {
        if (label) label.textContent = 'Selected';
        announce('Text selected — press Ctrl+C');
      } else {
        if (label) label.textContent = 'Copy manually';
        announce('Clipboard unavailable — please copy the text manually');
      }

      const timer = setTimeout(() => {
        btn.classList.remove('is-copied');
        if (label) label.textContent = defaultLabel;
      }, 2200);
      copyTimers.set(btn, timer);
    });
  });

  /* ----------------------------------------------------------
   * 7. CLI Quick-Start Tabs
   * ---------------------------------------------------------- */
  const CLI_SNIPPETS = {
    batch: {
      raw: 'rustlink-cli.exe send 192.168.1.42:45317 ./photos ./report.pdf --tcp\nGet-FileHash rustlink-windows.exe -Algorithm SHA256',
      lines: [
        { type: 'comment', text: '# Send multiple files and nested folders over 4-stream TCP+TLS 1.3' },
        { type: 'cmd', bin: 'rustlink-cli.exe', args: ' send 192.168.1.42:45317 ./photos ./report.pdf --tcp' },
        { type: 'blank' },
        { type: 'comment', text: '# Verify release checksum on Windows PowerShell' },
        { type: 'cmd', bin: 'Get-FileHash', args: ' rustlink-windows.exe -Algorithm SHA256' }
      ]
    },
    discover: {
      raw: 'rustlink-cli.exe discover\nrustlink-cli.exe serve\nrustlink-cli.exe qr',
      lines: [
        { type: 'comment', text: '# Discover nearby RustLink peers on local Wi-Fi (UDP 45318)' },
        { type: 'cmd', bin: 'rustlink-cli.exe', args: ' discover' },
        { type: 'blank' },
        { type: 'comment', text: '# Start receiver or generate a pairing QR code' },
        { type: 'cmd', bin: 'rustlink-cli.exe', args: ' serve' },
        { type: 'cmd', bin: 'rustlink-cli.exe', args: ' qr' }
      ]
    },
    bench: {
      raw: 'rustlink-cli.exe bench-loopback --mb 256\nrustlink-cli.exe bench-profile --mb 128',
      lines: [
        { type: 'comment', text: '# Reproduce the 256 MiB encrypted disk-to-disk loopback benchmark' },
        { type: 'cmd', bin: 'rustlink-cli.exe', args: ' bench-loopback --mb 256' },
        { type: 'blank' },
        { type: 'comment', text: '# Profile raw BLAKE3, disk, TCP, TLS 1.3, and QUIC ceilings' },
        { type: 'cmd', bin: 'rustlink-cli.exe', args: ' bench-profile --mb 128' }
      ]
    }
  };

  const cliSnippet = document.getElementById('cliSnippet');
  const copyCliBtn = document.getElementById('copyCliBtn');
  const cliTabs = Array.from(document.querySelectorAll('[data-cli]'));

  const renderCli = (key) => {
    const snippet = CLI_SNIPPETS[key];
    if (!snippet || !cliSnippet) return;

    cliSnippet.textContent = '';
    snippet.lines.forEach((line, idx) => {
      if (line.type === 'comment') {
        const span = document.createElement('span');
        span.className = 'tok-comment';
        span.textContent = line.text;
        cliSnippet.append(span);
      } else if (line.type === 'cmd') {
        const bin = document.createElement('span');
        bin.className = 'tok-cmd';
        bin.textContent = line.bin;
        cliSnippet.append(bin, document.createTextNode(line.args));
      }
      if (idx < snippet.lines.length - 1) {
        cliSnippet.append(document.createTextNode('\n'));
      }
    });

    if (copyCliBtn) {
      copyCliBtn.dataset.copy = snippet.raw;
    }
  };

  cliTabs.forEach((tab) => {
    tab.addEventListener('click', () => {
      const key = tab.dataset.cli;
      cliTabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle('is-active', active);
        t.setAttribute('aria-selected', String(active));
      });
      renderCli(key);
    });
  });

  /* ----------------------------------------------------------
   * 8. FAQ Accordion
   * ---------------------------------------------------------- */
  const faqTriggers = Array.from(document.querySelectorAll('.faq-trigger'));
  faqTriggers.forEach((trigger) => {
    trigger.addEventListener('click', () => {
      const panelId = trigger.getAttribute('aria-controls');
      const panel = panelId ? document.getElementById(panelId) : null;
      if (!panel) return;

      const isOpen = trigger.getAttribute('aria-expanded') === 'true';

      faqTriggers.forEach((other) => {
        if (other === trigger) return;
        const otherPanelId = other.getAttribute('aria-controls');
        const otherPanel = otherPanelId ? document.getElementById(otherPanelId) : null;
        other.setAttribute('aria-expanded', 'false');
        if (otherPanel) otherPanel.hidden = true;
      });

      trigger.setAttribute('aria-expanded', String(!isOpen));
      panel.hidden = isOpen;
    });
  });

  /* ----------------------------------------------------------
   * 9. Subtle Bento Card Spotlight Glow (desktop pointers only)
   * ---------------------------------------------------------- */
  if (!prefersReducedMotion && window.matchMedia('(hover: hover) and (pointer: fine)').matches) {
    document.querySelectorAll('.spotlight-card').forEach((card) => {
      card.addEventListener('pointermove', (e) => {
        const rect = card.getBoundingClientRect();
        card.style.setProperty('--mx', `${e.clientX - rect.left}px`);
        card.style.setProperty('--my', `${e.clientY - rect.top}px`);
      });
    });
  }
})();
