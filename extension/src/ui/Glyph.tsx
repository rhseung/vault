type GlyphProps = {
  size?: number;
};

export function Glyph({ size = 16 }: GlyphProps) {
  return (
    <svg className="glyph" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <g transform="rotate(-9 12 8)">
        <rect
          x="5"
          y="3.6"
          width="14"
          height="9"
          rx="2.6"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.7"
          opacity="0.55"
        />
      </g>
      <path
        fill="currentColor"
        fillRule="evenodd"
        d="M5.7 9h12.6a3.2 3.2 0 0 1 3.2 3.2v5.1a3.2 3.2 0 0 1-3.2 3.2H5.7a3.2 3.2 0 0 1-3.2-3.2v-5.1A3.2 3.2 0 0 1 5.7 9Zm1.3 4.4a1.35 1.35 0 1 0 0 2.7 1.35 1.35 0 0 0 0-2.7Zm3.6 0a1.35 1.35 0 1 0 0 2.7 1.35 1.35 0 0 0 0-2.7Zm3.6 0a1.35 1.35 0 1 0 0 2.7 1.35 1.35 0 0 0 0-2.7Zm3.4-1.2a.7.7 0 0 0-.7.7v3.7a.7.7 0 0 0 1.4 0v-3.7a.7.7 0 0 0-.7-.7Z"
      />
    </svg>
  );
}
