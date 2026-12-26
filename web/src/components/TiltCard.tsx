import { motion, useMotionTemplate, useMotionValue, useSpring } from 'framer-motion';
import type { ReactNode, MouseEvent } from 'react';

interface TiltCardProps {
  children: ReactNode;
  className?: string;
}

/**
 * Interactive dark-glass card with subtle 3D perspective tilt and cursor-tracking violet spotlight.
 */
export function TiltCard({ children, className = '' }: TiltCardProps) {
  const rx = useMotionValue(0);
  const ry = useMotionValue(0);
  const mx = useMotionValue(50);
  const my = useMotionValue(50);
  const glowOpacity = useMotionValue(0);

  const srx = useSpring(rx, { stiffness: 260, damping: 24 });
  const sry = useSpring(ry, { stiffness: 260, damping: 24 });
  const spotBg = useMotionTemplate`radial-gradient(360px circle at ${mx}% ${my}%, rgba(136, 85, 255, 0.16), transparent 65%)`;

  const handleMove = (e: MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - rect.left) / rect.width;
    const py = (e.clientY - rect.top) / rect.height;
    rx.set((0.5 - py) * 7);
    ry.set((px - 0.5) * 7);
    mx.set(px * 100);
    my.set(py * 100);
    glowOpacity.set(1);
  };

  const handleLeave = () => {
    rx.set(0);
    ry.set(0);
    glowOpacity.set(0);
  };

  return (
    <motion.div
      onMouseMove={handleMove}
      onMouseLeave={handleLeave}
      style={{
        rotateX: srx,
        rotateY: sry,
        transformPerspective: 1000,
      }}
      className={`group relative overflow-hidden rounded-2xl glass-card transition-colors duration-300 hover:border-white/20 ${className}`}
    >
      <motion.div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 transition-opacity duration-300"
        style={{ background: spotBg, opacity: glowOpacity }}
      />
      <div className="relative z-10 h-full">{children}</div>
    </motion.div>
  );
}
