const symbol = "M 0.11073 25.9654 L 8.63668 5.48097 L 19.98616 0 L 19.98616 7.41869 L 13.2872 10.57439 Z M 0.22145 26.13149 L 13.2872 13.67474 L 27.46021 7.58478 L 27.23875 15.50173 C 16.27682 19.04498 5.86851 22.58824 0.22145 26.13149 Z M 0 26.46367 C 6.20069 23.75087 22.47751 20.09689 32 18.15917 L 28.78893 26.46367 Z";

export default function SkeelLogo({ size = 22 }: { size?: number }) {
  return (
    <svg aria-hidden="true" width={size} height={size} viewBox="0 0 32 32" fill="currentColor">
      <path transform="translate(0 2.7681660899653977)" d={symbol} fillRule="nonzero" />
    </svg>
  );
}

export function Brand({ size = 22 }: { size?: number }) {
  return <div className="brand"><SkeelLogo size={size} />Skeel</div>;
}

export function WelcomeIllustration() {
  return (
    <svg className="onboarding-art" viewBox="0 0 456 376" aria-hidden="true">
      {Array.from({ length: 18 }, (_, i) => {
        const layer = 17 - i;
        return (
          <path key={layer} d={symbol} vectorEffect="non-scaling-stroke"
            transform={`translate(${95 + 2 * layer} ${39.47 + 6 * layer}) scale(7.125)`}
            stroke={layer === 0 ? "none" : layer > 5 ? "var(--stroke)" : "var(--muted)"}
            fill={layer === 0 ? "currentColor" : "none"} />
        );
      })}
    </svg>
  );
}

export function ConnectionIllustration({ importing }: { importing: boolean }) {
  const labels = importing
    ? ["~/.claude", "~/.codex", "~/.config/opencode", "~/.cursor", "~/.gemini"]
    : ["T3 Code", "Claude Code", "Codex", "Cursor", "VS Code"];
  return (
    <svg className="onboarding-art" viewBox="0 0 456 376" aria-hidden="true">
      <path d={symbol} transform={`translate(${importing ? 323 : 48} 156) scale(2.5)`} fill="currentColor" />
      {labels.map((text, i) => {
        const y = 36 + i * 76;
        return (
          <g key={text} fill="var(--secondary)">
            <path d={importing ? `M180 ${y} C244 ${y} 246 189 313 189` : `M135 189 C199 189 201 ${y} 264 ${y}`}
              stroke="var(--muted)" fill="none" />
            <circle cx={importing ? 180 : 264} cy={y} r={2} />
            <text x={importing ? 163 : 280} y={y + 5} textAnchor={importing ? "end" : "start"}
              fontFamily="var(--mono)" fontSize={importing ? 13 : 14}>{text}</text>
          </g>
        );
      })}
    </svg>
  );
}

export function EmptyIllustration() {
  return (
    <svg width="289" viewBox="0 0 289 286" aria-hidden="true">
      {Array.from({ length: 9 }, (_, i) => (
        <path key={i} transform={`translate(${50 - i * 5} ${93 - i * 10})`}
          fill="var(--rail)" stroke={i < 4 ? "var(--line)" : i < 8 ? "var(--stroke)" : "var(--quiet)"}
          d="M 10 0 H 75 Q 81 0 86 5 L 102 21 H 226 Q 236 21 236 31 V 164 Q 236 174 226 174 H 10 Q 0 174 0 164 V 10 Q 0 0 10 0 Z" />
      ))}
      <path transform="translate(96 81) scale(2.0625)" d={symbol} fill="var(--secondary)" />
    </svg>
  );
}
