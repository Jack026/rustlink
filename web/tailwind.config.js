/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        obsidian: '#080810',
        surface: '#0f0e1a',
        panel: '#151324',
        electric: '#8855FF',
        violetGlow: '#a78bfa',
        indigoDeep: '#5b2ee8',
        signal: '#22c55e',
      },
      fontFamily: {
        sans: [
          'Segoe UI',
          'Inter',
          'system-ui',
          '-apple-system',
          'BlinkMacSystemFont',
          'Roboto',
          'sans-serif',
        ],
        mono: [
          'Cascadia Code',
          'JetBrains Mono',
          'ui-monospace',
          'SFMono-Regular',
          'Consolas',
          'monospace',
        ],
      },
      boxShadow: {
        glass: '0 20px 60px rgba(0, 0, 0, 0.55), inset 0 1px 0 rgba(255, 255, 255, 0.08)',
        glow: '0 0 40px rgba(136, 85, 255, 0.35)',
        glowSoft: '0 0 60px rgba(136, 85, 255, 0.16)',
      },
    },
  },
  plugins: [],
};
