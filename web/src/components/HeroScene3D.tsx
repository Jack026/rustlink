import { Float, RoundedBox, Sparkles } from '@react-three/drei';
import { Canvas, useFrame } from '@react-three/fiber';
import { Component, Suspense, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import * as THREE from 'three';

function createLaptopScreenTexture(): THREE.CanvasTexture {
  const c = document.createElement('canvas');
  c.width = 768;
  c.height = 480;
  const ctx = c.getContext('2d');
  if (ctx) {
    ctx.fillStyle = '#090810';
    ctx.fillRect(0, 0, c.width, c.height);
    // Sidebar
    ctx.fillStyle = '#0f0d1b';
    ctx.fillRect(0, 0, 148, 480);
    ctx.fillStyle = 'rgba(255,255,255,0.07)';
    ctx.fillRect(148, 0, 1, 480);
    // Purple R badge
    ctx.fillStyle = '#8855FF';
    ctx.beginPath();
    ctx.roundRect(22, 24, 30, 30, 8);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 17px Segoe UI, sans-serif';
    ctx.fillText('R', 31, 45);
    ctx.font = 'bold 18px Segoe UI, sans-serif';
    ctx.fillText('RustLink', 62, 45);
    // Active nav pill
    ctx.fillStyle = '#6d4aff';
    ctx.beginPath();
    ctx.roundRect(14, 82, 120, 34, 9);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = '600 14px Segoe UI, sans-serif';
    ctx.fillText('Home', 32, 104);
    ctx.fillStyle = '#8c84ad';
    ['Transfers', 'Settings', 'About'].forEach((label, i) => {
      ctx.fillText(label, 32, 148 + i * 40);
    });
    // Connected pill
    ctx.fillStyle = '#151226';
    ctx.strokeStyle = 'rgba(255,255,255,0.09)';
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.roundRect(174, 28, 568, 66, 14);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = '#22c55e';
    ctx.beginPath();
    ctx.arc(204, 52, 6, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 16px Segoe UI, sans-serif';
    ctx.fillText('Connected', 220, 58);
    ctx.fillStyle = '#a098c0';
    ctx.font = '14px Segoe UI, sans-serif';
    ctx.fillText('Android device ready', 220, 79);
    // Dropzone
    ctx.fillStyle = 'rgba(136,85,255,0.08)';
    ctx.strokeStyle = 'rgba(136,85,255,0.65)';
    ctx.setLineDash([8, 6]);
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.roundRect(174, 114, 568, 178, 18);
    ctx.fill();
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.fillStyle = '#8855FF';
    ctx.beginPath();
    ctx.arc(458, 178, 28, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 26px Segoe UI, sans-serif';
    ctx.fillText('↑', 449, 187);
    ctx.font = 'bold 19px Segoe UI, sans-serif';
    ctx.fillText('Drag & Drop Files Here', 352, 236);
    ctx.fillStyle = '#a098c0';
    ctx.font = '13px Segoe UI, sans-serif';
    ctx.fillText('or Browse Files & Folders', 376, 260);
    // Recent rows
    const rows = [
      { label: 'IMG', name: 'Vacation_Photo.jpg', sub: 'Sent • 2.4 MB', col: '#2563eb' },
      { label: 'ZIP', name: 'Project_Source.zip', sub: 'Sent • 85 MB', col: '#d97706' },
      { label: 'MP4', name: 'Demo_Clip.mp4', sub: 'Sent • 45 MB', col: '#e11d48' },
    ];
    rows.forEach((r, i) => {
      const y = 316 + i * 50;
      ctx.fillStyle = '#141124';
      ctx.beginPath();
      ctx.roundRect(174, y, 568, 42, 10);
      ctx.fill();
      ctx.fillStyle = r.col;
      ctx.beginPath();
      ctx.roundRect(186, y + 7, 42, 28, 6);
      ctx.fill();
      ctx.fillStyle = '#ffffff';
      ctx.font = 'bold 11px Segoe UI, sans-serif';
      ctx.fillText(r.label, 194, y + 25);
      ctx.font = '600 14px Segoe UI, sans-serif';
      ctx.fillText(r.name, 240, y + 21);
      ctx.fillStyle = '#22c55e';
      ctx.font = '11px Segoe UI, sans-serif';
      ctx.fillText(r.sub, 240, y + 35);
      ctx.beginPath();
      ctx.arc(718, y + 21, 9, 0, Math.PI * 2);
      ctx.fillStyle = 'rgba(34,197,94,0.18)';
      ctx.fill();
      ctx.fillStyle = '#22c55e';
      ctx.font = 'bold 12px Segoe UI, sans-serif';
      ctx.fillText('✓', 713, y + 25);
    });
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

function createPhoneScreenTexture(): THREE.CanvasTexture {
  const c = document.createElement('canvas');
  c.width = 360;
  c.height = 740;
  const ctx = c.getContext('2d');
  if (ctx) {
    ctx.fillStyle = '#090810';
    ctx.fillRect(0, 0, c.width, c.height);
    // Notch pill
    ctx.fillStyle = '#030306';
    ctx.beginPath();
    ctx.roundRect(128, 16, 104, 22, 11);
    ctx.fill();
    // Brand
    ctx.fillStyle = '#8855FF';
    ctx.beginPath();
    ctx.roundRect(24, 62, 34, 34, 10);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 20px Segoe UI, sans-serif';
    ctx.fillText('R', 34, 86);
    ctx.font = 'bold 22px Segoe UI, sans-serif';
    ctx.fillText('RustLink', 70, 87);
    // Connected PC card
    ctx.fillStyle = '#151226';
    ctx.strokeStyle = 'rgba(255,255,255,0.09)';
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.roundRect(24, 124, 312, 92, 20);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = '#22c55e';
    ctx.beginPath();
    ctx.arc(48, 158, 7, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 17px Segoe UI, sans-serif';
    ctx.fillText('Connected', 66, 164);
    ctx.fillStyle = '#a098c0';
    ctx.font = '14px Segoe UI, sans-serif';
    ctx.fillText('Windows PC • LAN', 66, 190);
    // Two action tiles
    [
      { x: 24, label: 'Receive', icon: '↓' },
      { x: 186, label: 'Send', icon: '↑' },
    ].forEach((tile) => {
      ctx.fillStyle = '#19152d';
      ctx.strokeStyle = 'rgba(136,85,255,0.35)';
      ctx.beginPath();
      ctx.roundRect(tile.x, 240, 150, 126, 20);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = '#a78bfa';
      ctx.font = 'bold 34px Segoe UI, sans-serif';
      ctx.fillText(tile.icon, tile.x + 65, 298);
      ctx.fillStyle = '#f8f7ff';
      ctx.font = '600 16px Segoe UI, sans-serif';
      ctx.fillText(tile.label, tile.x + 48, 336);
    });
    // Activity rows
    ctx.fillStyle = '#f8f7ff';
    ctx.font = 'bold 16px Segoe UI, sans-serif';
    ctx.fillText('Recent Activity', 24, 412);
    const items = [
      { tag: 'PNG', name: 'Screenshot.png', sub: 'Received • 1.8 MB', col: '#2563eb' },
      { tag: 'MP4', name: 'Video.mp4', sub: 'Received • 45 MB', col: '#e11d48' },
      { tag: 'PDF', name: 'Notes.pdf', sub: 'Received • 320 KB', col: '#dc2626' },
    ];
    items.forEach((it, i) => {
      const y = 434 + i * 74;
      ctx.fillStyle = '#141124';
      ctx.beginPath();
      ctx.roundRect(24, y, 312, 60, 14);
      ctx.fill();
      ctx.fillStyle = it.col;
      ctx.beginPath();
      ctx.roundRect(38, y + 12, 46, 36, 9);
      ctx.fill();
      ctx.fillStyle = '#fff';
      ctx.font = 'bold 12px Segoe UI, sans-serif';
      ctx.fillText(it.tag, 47, y + 35);
      ctx.font = '600 15px Segoe UI, sans-serif';
      ctx.fillText(it.name, 98, y + 29);
      ctx.fillStyle = '#22c55e';
      ctx.font = '12px Segoe UI, sans-serif';
      ctx.fillText(it.sub, 98, y + 48);
    });
    // Bottom nav bar
    ctx.fillStyle = '#0e0c1a';
    ctx.fillRect(0, 672, 360, 68);
    ctx.fillStyle = '#8855FF';
    ctx.font = 'bold 13px Segoe UI, sans-serif';
    ctx.fillText('Home', 48, 712);
    ctx.fillStyle = '#7e76a0';
    ctx.fillText('Files', 164, 712);
    ctx.fillText('Settings', 268, 712);
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

function createFileCardTexture(tag: string, title: string, accent: string): THREE.CanvasTexture {
  const c = document.createElement('canvas');
  c.width = 256;
  c.height = 144;
  const ctx = c.getContext('2d');
  if (ctx) {
    ctx.fillStyle = '#141126';
    ctx.fillRect(0, 0, 256, 144);
    ctx.strokeStyle = 'rgba(255,255,255,0.16)';
    ctx.lineWidth = 4;
    ctx.strokeRect(2, 2, 252, 140);
    ctx.fillStyle = accent;
    ctx.beginPath();
    ctx.roundRect(18, 22, 62, 32, 9);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 16px Segoe UI, sans-serif';
    ctx.fillText(tag, 31, 44);
    ctx.fillStyle = '#f8f7ff';
    ctx.font = 'bold 19px Segoe UI, sans-serif';
    ctx.fillText(title, 18, 92);
    ctx.fillStyle = 'rgba(255,255,255,0.22)';
    ctx.fillRect(18, 110, 140, 6);
    ctx.fillStyle = '#22c55e';
    ctx.beginPath();
    ctx.arc(224, 38, 8, 0, Math.PI * 2);
    ctx.fill();
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

function LaptopModel({ screenTex }: { screenTex: THREE.CanvasTexture }) {
  return (
    <group position={[-1.55, -0.22, 0]} rotation={[0.08, 0.34, -0.02]}>
      {/* Base chassis */}
      <RoundedBox args={[3.5, 0.14, 2.35]} radius={0.05} smoothness={4} position={[0, -0.78, 0.55]}>
        <meshStandardMaterial color="#1a1929" metalness={0.82} roughness={0.28} />
      </RoundedBox>
      {/* Keyboard recessed plate */}
      <mesh position={[0, -0.705, 0.35]} rotation={[-Math.PI / 2, 0, 0]}>
        <planeGeometry args={[2.95, 1.15]} />
        <meshStandardMaterial color="#0b0a14" roughness={0.6} metalness={0.2} />
      </mesh>
      {/* Trackpad */}
      <mesh position={[0, -0.705, 1.24]} rotation={[-Math.PI / 2, 0, 0]}>
        <planeGeometry args={[0.92, 0.54]} />
        <meshStandardMaterial color="#232036" roughness={0.35} metalness={0.65} />
      </mesh>
      {/* Screen lid */}
      <group position={[0, -0.72, -0.58]} rotation={[-0.2, 0, 0]}>
        <RoundedBox args={[3.48, 2.28, 0.09]} radius={0.05} smoothness={4} position={[0, 1.14, 0]}>
          <meshStandardMaterial color="#171526" metalness={0.8} roughness={0.25} />
        </RoundedBox>
        {/* Rim glow accent */}
        <mesh position={[0, 1.14, 0.046]}>
          <planeGeometry args={[3.26, 2.04]} />
          <meshBasicMaterial map={screenTex} />
        </mesh>
        {/* Subtle violet bezel rim */}
        <pointLight position={[0, 1.1, 0.55]} intensity={1.8} distance={4.5} color="#8855FF" />
      </group>
    </group>
  );
}

function PhoneModel({ screenTex }: { screenTex: THREE.CanvasTexture }) {
  return (
    <group position={[2.22, -0.05, 0.48]} rotation={[0.04, -0.4, 0.04]}>
      <RoundedBox args={[1.3, 2.66, 0.14]} radius={0.14} smoothness={6}>
        <meshStandardMaterial color="#1c1930" metalness={0.85} roughness={0.22} />
      </RoundedBox>
      <mesh position={[0, 0, 0.072]}>
        <planeGeometry args={[1.18, 2.5]} />
        <meshBasicMaterial map={screenTex} />
      </mesh>
      <pointLight position={[0, 0.2, 0.8]} intensity={1.3} distance={3.5} color="#6f8bff" />
    </group>
  );
}

function TransferArcAndFiles() {
  const pulse1 = useRef<THREE.Mesh>(null);
  const pulse2 = useRef<THREE.Mesh>(null);
  const file1 = useRef<THREE.Group>(null);
  const file2 = useRef<THREE.Group>(null);
  const file3 = useRef<THREE.Group>(null);
  const file4 = useRef<THREE.Group>(null);

  const curveTop = useMemo(
    () =>
      new THREE.CatmullRomCurve3([
        new THREE.Vector3(-0.35, 0.35, 0.15),
        new THREE.Vector3(0.45, 1.25, 0.65),
        new THREE.Vector3(1.28, 0.96, 0.72),
        new THREE.Vector3(1.88, 0.22, 0.55),
      ]),
    [],
  );

  const curveLow = useMemo(
    () =>
      new THREE.CatmullRomCurve3([
        new THREE.Vector3(-0.25, -0.18, 0.25),
        new THREE.Vector3(0.55, -0.82, 0.85),
        new THREE.Vector3(1.38, -0.62, 0.78),
        new THREE.Vector3(1.9, -0.05, 0.56),
      ]),
    [],
  );

  const texDoc = useMemo(() => createFileCardTexture('DOC', 'Brief.pdf', '#dc2626'), []);
  const texImg = useMemo(() => createFileCardTexture('IMG', 'Photo.jpg', '#2563eb'), []);
  const texVid = useMemo(() => createFileCardTexture('VID', 'Clip.mp4', '#8855FF'), []);
  const texDir = useMemo(() => createFileCardTexture('DIR', 'Trip/', '#d97706'), []);

  useEffect(() => {
    return () => {
      texDoc.dispose();
      texImg.dispose();
      texVid.dispose();
      texDir.dispose();
    };
  }, [texDoc, texImg, texVid, texDir]);

  useFrame(({ clock }) => {
    const t = clock.getElapsedTime();
    if (pulse1.current) {
      pulse1.current.position.copy(curveTop.getPointAt((t * 0.38) % 1));
    }
    if (pulse2.current) {
      pulse2.current.position.copy(curveLow.getPointAt((t * 0.32 + 0.45) % 1));
    }
    if (file1.current) {
      file1.current.position.copy(curveTop.getPointAt((t * 0.16) % 1));
      file1.current.rotation.y = Math.sin(t * 0.9) * 0.25;
      file1.current.rotation.z = Math.cos(t * 0.7) * 0.08;
    }
    if (file2.current) {
      file2.current.position.copy(curveTop.getPointAt((t * 0.16 + 0.5) % 1));
      file2.current.rotation.y = -Math.sin(t * 0.8) * 0.22;
    }
    if (file3.current) {
      file3.current.position.copy(curveLow.getPointAt((t * 0.14 + 0.22) % 1));
      file3.current.rotation.y = Math.cos(t * 0.7) * 0.24;
    }
    if (file4.current) {
      file4.current.position.copy(curveLow.getPointAt((t * 0.14 + 0.74) % 1));
      file4.current.rotation.y = Math.sin(t * 0.6) * 0.2;
    }
  });

  const makeCard = (
    ref: React.RefObject<THREE.Group | null>,
    tex: THREE.CanvasTexture,
  ) => (
    <group ref={ref} scale={0.62}>
      <RoundedBox args={[0.92, 0.52, 0.035]} radius={0.05} smoothness={3}>
        <meshStandardMaterial color="#18142b" metalness={0.5} roughness={0.3} />
      </RoundedBox>
      <mesh position={[0, 0, 0.02]}>
        <planeGeometry args={[0.88, 0.48]} />
        <meshBasicMaterial map={tex} />
      </mesh>
    </group>
  );

  return (
    <group>
      <mesh>
        <tubeGeometry args={[curveTop, 64, 0.018, 8, false]} />
        <meshBasicMaterial color="#9b72ff" transparent opacity={0.6} />
      </mesh>
      <mesh>
        <tubeGeometry args={[curveLow, 64, 0.014, 8, false]} />
        <meshBasicMaterial color="#5b8cff" transparent opacity={0.45} />
      </mesh>

      <mesh ref={pulse1}>
        <sphereGeometry args={[0.075, 16, 16]} />
        <meshBasicMaterial color="#d8b4fe" />
      </mesh>
      <mesh ref={pulse2}>
        <sphereGeometry args={[0.06, 16, 16]} />
        <meshBasicMaterial color="#7dd3fc" />
      </mesh>

      {makeCard(file1, texDoc)}
      {makeCard(file2, texImg)}
      {makeCard(file3, texVid)}
      {makeCard(file4, texDir)}
    </group>
  );
}

function SceneContent() {
  const rig = useRef<THREE.Group>(null);
  const laptopTex = useMemo(() => createLaptopScreenTexture(), []);
  const phoneTex = useMemo(() => createPhoneScreenTexture(), []);

  useEffect(() => {
    return () => {
      laptopTex.dispose();
      phoneTex.dispose();
    };
  }, [laptopTex, phoneTex]);

  useFrame(({ pointer }) => {
    if (!rig.current) return;
    rig.current.rotation.y = THREE.MathUtils.lerp(rig.current.rotation.y, pointer.x * 0.22, 0.05);
    rig.current.rotation.x = THREE.MathUtils.lerp(rig.current.rotation.x, -pointer.y * 0.1, 0.05);
  });

  return (
    <>
      <ambientLight intensity={0.7} />
      <hemisphereLight args={['#a78bfa', '#0c0a18', 0.9]} />
      <directionalLight position={[4, 6, 5]} intensity={1.7} color="#f5f3ff" />
      <directionalLight position={[-6, 3, -2]} intensity={1.1} color="#8855FF" />
      <pointLight position={[0, -2, 3]} intensity={1.2} color="#4f46e5" />

      <group ref={rig} position={[0, 0.05, 0]} scale={0.94}>
        <Float speed={1.4} rotationIntensity={0.08} floatIntensity={0.28}>
          <LaptopModel screenTex={laptopTex} />
        </Float>
        <Float speed={1.7} rotationIntensity={0.12} floatIntensity={0.34}>
          <PhoneModel screenTex={phoneTex} />
        </Float>
        <TransferArcAndFiles />
      </group>

      <Sparkles count={48} scale={[8.5, 4.5, 3]} size={2.2} speed={0.28} color="#a78bfa" opacity={0.55} />
    </>
  );
}

class SceneBoundary extends Component<{ children: ReactNode; fallback: ReactNode }, { hasError: boolean }> {
  state = { hasError: false };
  static getDerivedStateFromError() {
    return { hasError: true };
  }
  render() {
    return this.state.hasError ? this.props.fallback : this.props.children;
  }
}

function TelemetryPills({ showOrbitHint }: { showOrbitHint: boolean }) {
  return (
    <>
      {/* Top-left Security Pill */}
      <div className="pointer-events-none absolute top-3.5 left-3.5 sm:top-4 sm:left-4 z-20 inline-flex items-center gap-2 rounded-full border border-white/15 bg-[#0a0814]/88 px-3 py-1.5 text-[11px] backdrop-blur-md shadow-[0_8px_24px_rgba(0,0,0,0.45)]">
        <span className="h-2 w-2 rounded-full bg-[#22c55e] shadow-[0_0_8px_#22c55e]" />
        <span className="font-mono font-semibold text-white">TLS 1.3</span>
        <span className="hidden sm:inline text-[#b8b0d6]">AES-128-GCM · Pinned</span>
      </div>

      {/* Bottom Bar: optional orbit hint + BLAKE3 peak badge */}
      <div className="pointer-events-none absolute bottom-3.5 left-3.5 right-3.5 sm:bottom-4 sm:left-4 sm:right-4 z-20 flex flex-wrap items-center justify-between gap-2 text-[11px]">
        {showOrbitHint ? (
          <span className="hidden sm:inline-flex items-center gap-2 rounded-full border border-white/10 bg-black/55 px-3 py-1.5 font-medium text-white/75 backdrop-blur-md">
            Move cursor to orbit · 3D preview
          </span>
        ) : (
          <span />
        )}
        <span className="ml-auto inline-flex items-center gap-2 rounded-full border border-[#22c55e]/35 bg-[#0c1714]/85 px-3 py-1.5 backdrop-blur-md shadow-[0_8px_24px_rgba(0,0,0,0.45)]">
          <span className="inline-flex h-4 w-4 items-center justify-center rounded-full bg-[#22c55e]/20 text-[10px] font-bold text-[#4ade80]">
            ✓
          </span>
          <span className="font-mono font-semibold text-white">BLAKE3 Verified</span>
          <span className="hidden sm:inline font-mono text-[#86efac] tabular-nums">
            748.5 MiB/s loopback
          </span>
        </span>
      </div>
    </>
  );
}

export function HeroScene3D() {
  const [canWebGL, setCanWebGL] = useState(true);

  useEffect(() => {
    try {
      const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      if (reduced) {
        setCanWebGL(false);
        return;
      }
      const canvas = document.createElement('canvas');
      const ok = !!(canvas.getContext('webgl2') || canvas.getContext('webgl'));
      setCanWebGL(ok);
    } catch {
      setCanWebGL(false);
    }
  }, []);

  const fallback = (
    <div className="relative h-[340px] sm:h-[430px] lg:h-[510px] w-full overflow-hidden rounded-3xl border border-white/10 bg-[#0d0b19] shadow-[0_30px_100px_rgba(0,0,0,0.6),0_0_80px_rgba(136,85,255,0.14)]">
      <img
        src="./hero-devices.png"
        alt="RustLink connecting a Windows laptop and Android smartphone over glowing violet peer-to-peer transfer arcs"
        className="h-full w-full object-cover"
      />
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#080810]/60 via-transparent to-[#080810]/25"
      />
      <TelemetryPills showOrbitHint={false} />
    </div>
  );

  if (!canWebGL) {
    return fallback;
  }

  return (
    <SceneBoundary fallback={fallback}>
      <div className="relative h-[340px] sm:h-[430px] lg:h-[510px] w-full overflow-hidden rounded-3xl border border-white/[0.08] bg-gradient-to-b from-[#131024]/60 via-[#0a0914]/50 to-[#080810]/70 shadow-[0_30px_100px_rgba(0,0,0,0.6),0_0_80px_rgba(136,85,255,0.14)]">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -top-24 left-1/2 h-64 w-[520px] -translate-x-1/2 rounded-full bg-[#8855FF]/20 blur-[90px]"
        />
        <div className="relative z-0 h-full w-full">
          <Suspense fallback={fallback}>
            <Canvas
              dpr={[1, 2]}
              camera={{ position: [0, 0.4, 7.1], fov: 36 }}
              gl={{ antialias: true, alpha: true, powerPreference: 'high-performance' }}
              role="img"
              aria-label="Interactive 3D visualization of RustLink transferring floating documents, photos, videos, and folders between a Windows laptop and an Android smartphone"
            >
              <SceneContent />
            </Canvas>
          </Suspense>
        </div>
        <TelemetryPills showOrbitHint />
      </div>
    </SceneBoundary>
  );
}
