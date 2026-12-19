import { type ReactNode, useEffect } from "react";

import { IconButton } from "./Button";
import { CloseIcon } from "./icons";
import { Monogram } from "./List";

type PanelProps = {
  title: string;
  site: string;
  onClose?: () => void;
  footer?: ReactNode;
  children: ReactNode;
};

export function SiteIcon({ site }: { site: string }) {
  return (
    <span className="panel__site" aria-hidden="true">
      <Monogram
        text={site.toUpperCase()}
        background="var(--color-fill)"
        foreground="var(--color-text-secondary)"
      />
    </span>
  );
}

// 페이지 오른쪽 위에 뜨는 패널의 틀. Esc로 닫는다.
export function Panel({ title, site, onClose, footer, children }: PanelProps) {
  useEffect(() => {
    if (onClose === undefined) {
      return undefined;
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  return (
    <div className="vault-root panel" role="dialog" aria-label={title}>
      <header className="panel__header">
        <SiteIcon site={site} />
        <span className="panel__title">{title}</span>
        {onClose === undefined ? null : (
          <IconButton label="닫기" onClick={onClose}>
            <CloseIcon size={14} />
          </IconButton>
        )}
      </header>
      <div className="panel__body">{children}</div>
      {footer === undefined ? null : <footer className="panel__footer">{footer}</footer>}
    </div>
  );
}

export function KeyCap({ text }: { text: string }) {
  return <kbd className="key-cap">{text}</kbd>;
}

export function CountdownRing({
  remaining,
  period,
  size = 16,
}: {
  remaining: number;
  period: number;
  size?: number;
}) {
  const radius = (size - 3) / 2;
  const length = 2 * Math.PI * radius;
  const left = Math.max(0, Math.min(1, remaining / period));
  const warning = remaining <= 5;
  return (
    <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} aria-hidden="true">
      <circle
        cx={size / 2}
        cy={size / 2}
        r={radius}
        fill="none"
        stroke="var(--color-fill)"
        strokeWidth="2"
      />
      <circle
        cx={size / 2}
        cy={size / 2}
        r={radius}
        fill="none"
        stroke={warning ? "var(--color-warning)" : "var(--color-accent)"}
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={`${length * left} ${length}`}
        transform={`rotate(-90 ${size / 2} ${size / 2})`}
      />
    </svg>
  );
}

// 482913 → 482 913, 8자리는 4자리씩.
export function groupedCode(code: string): string {
  if (!/^\d+$/.test(code) || code.length < 6) {
    return code;
  }
  const half = code.length === 8 ? 4 : 3;
  return code.match(new RegExp(`.{1,${half}}`, "g"))?.join(" ") ?? code;
}
