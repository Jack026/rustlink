import { motion } from 'framer-motion';

interface LogoMarkProps {
  size?: number;
  className?: string;
  animate?: boolean;
}

/**
 * Animated geometric purple lightning-arrow "R" brand mark matching RustLink's native icons.
 */
export function LogoMark({ size = 34, className = '', animate = true }: LogoMarkProps) {
  return (
    <motion.svg
      width={size}
      height={size}
      viewBox="0 0 108 108"
      fill="none"
      className={className}
      aria-hidden="true"
      whileHover={animate ? { rotate: -4, scale: 1.06 } : undefined}
      transition={{ type: 'spring', stiffness: 420, damping: 24 }}
    >
      <defs>
        <linearGradient id="rlNavGrad" x1="12" y1="10" x2="96" y2="98" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#c4b5fd" />
          <stop offset="48%" stopColor="#8855FF" />
          <stop offset="100%" stopColor="#4c2ad8" />
        </linearGradient>
        <linearGradient id="rlNavBg" x1="0" y1="0" x2="108" y2="108" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#1b1533" />
          <stop offset="100%" stopColor="#09080f" />
        </linearGradient>
      </defs>
      <rect
        x="4"
        y="4"
        width="100"
        height="100"
        rx="26"
        fill="url(#rlNavBg)"
        stroke="rgba(167,139,250,0.42)"
        strokeWidth="2.5"
      />
      <path
        d="M29 24 L68 24 C80 24 85 32 82 43 C79 51 73 57 63 59 L79 84 L61 84 L48 61 L41 61 L35 84 L20 84 L26 60 L37 60 L40 48 L59 48 C64 48 67 45 68 41 C68.5 38 66 36 61 36 L40 36 L43 24 Z"
        fill="url(#rlNavGrad)"
      />
      <path d="M22 46 L46 46 L42 54 L20 54 Z" fill="#ddd6fe" opacity="0.95" />
    </motion.svg>
  );
}
