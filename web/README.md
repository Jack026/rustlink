# RustLink Web (`web/`)

Premium 3D SaaS marketing & download website for **RustLink**, built with **React 19 + TypeScript + Vite + Tailwind CSS + Framer Motion + Three.js (`@react-three/fiber` + `@react-three/drei`) + Lucide React**.

Designed for **100% free static deployment on GitHub Pages**.

## Local Development

```bash
cd web
npm install
npm run dev
```

Build production static bundle (`web/dist/`):

```bash
npm run build
npm run preview
```

## Central Configuration

All external links, release versions, download assets, and verified SHA-256 checksums live in one file:

- `web/src/config/site.ts`
  - `repoUrl`: `https://github.com/Jack026/rustlink`
  - `releasesUrl`: `https://github.com/Jack026/rustlink/releases/latest`
  - `buyMeACoffeeUrl`: `https://buymeacoffee.com/SouravJSDev`
  - `version`: `v0.6.0`
  - `useDirectAssetLinks`: defaults to `false` so download buttons safely open the Releases page instead of hitting a 404 before binaries are attached to a GitHub Release tag. Flip to `true` after uploading all 4 assets from `../dist/` to release tag `v0.6.0`.

## Free GitHub Pages Deployment

A ready-to-run workflow is included at `../.github/workflows/deploy-web.yml`.

1. Push the repository to GitHub (`https://github.com/Jack026/rustlink`, branch `main`).
2. Create a fine-grained personal access token with **Pages: write** permission and add it to the repository as the Actions secret `PAGES_TOKEN`. The workflow uses it to enable GitHub Pages if needed.
3. On every push touching `web/**`, GitHub Actions automatically runs `npm ci && npm run build` and deploys `web/dist/` to `https://jack026.github.io/rustlink/`.
4. Asset paths use `base: './'` inside `vite.config.ts`, so images, SVGs, CSS, and JS resolve correctly on both root domains and `/rustlink/` subpaths.

## Structure

```text
web/
├── public/
│   ├── rustlink-logo.svg        # Brand logo & favicon
│   └── hero-devices.png         # Fallback image & OpenGraph preview
├── src/
│   ├── config/site.ts           # Central GitHub, Releases, BMC & SHA-256 config
│   ├── components/
│   │   ├── HeroScene3D.tsx      # Real-time Three.js laptop + smartphone + floating files
│   │   ├── Navbar.tsx           # Sticky glass nav + mobile drawer
│   │   ├── ProductShowcase.tsx  # Interactive Windows & Android UI previews
│   │   ├── FeaturesSection.tsx  # 01–06 3D tilt cards
│   │   ├── HowItWorks.tsx       # 3-step interactive guide + animated transfer path
│   │   ├── CompatibilitySection.tsx
│   │   ├── DownloadSection.tsx  # Windows, Android, GitHub + copyable SHA-256 hashes
│   │   ├── SupportModal.tsx     # Non-blocking optional Buy Me a Coffee card
│   │   ├── SupportSection.tsx   # Dedicated community support band
│   │   ├── OpenSourceSection.tsx
│   │   ├── FaqSection.tsx
│   │   ├── LogoMark.tsx
│   │   ├── GithubIcon.tsx
│   │   ├── MagneticButton.tsx
│   │   ├── TiltCard.tsx
│   │   └── Footer.tsx
│   ├── App.tsx
│   ├── index.css
│   └── main.tsx
├── vite.config.ts
├── tailwind.config.js
└── package.json
```
