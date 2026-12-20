import { Button, IconButton } from "./Button";
import { Glyph } from "./Glyph";
import { ListRow, ListSurface, Monogram } from "./List";

import type { ReactNode } from "react";

export type PopupItem = {
  id: string;
  title: string;
  subtitle?: string;
  color?: string | null;
};

export type PopupState =
  | { kind: "loading" }
  | { kind: "no-host" }
  | { kind: "app-off" }
  | { kind: "locked"; unlocking: boolean }
  | { kind: "ready"; items: PopupItem[] };

type PopupViewProps = {
  state: PopupState;
  onUnlock?: () => void;
  onLock?: () => void;
  onCopy?: (text: string) => void;
};

export const INSTALL_COMMAND = "vault browser install";

function LockIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <rect x="3" y="7" width="10" height="7" rx="2" fill="currentColor" />
      <path
        d="M5.2 7V5.2a2.8 2.8 0 0 1 5.6 0V7"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
      />
    </svg>
  );
}

function Notice({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <section className="popup-notice">
      <span className="popup-notice__glyph">
        <Glyph size={28} />
      </span>
      <h1 className="popup-notice__title">{title}</h1>
      {children}
    </section>
  );
}

export function PopupView({ state, onUnlock, onLock, onCopy }: PopupViewProps) {
  switch (state.kind) {
    case "loading":
      return <main className="vault-root popup" aria-busy="true" />;
    case "no-host":
      return (
        <main className="vault-root popup">
          <Notice title="Vault 앱과 연결되지 않음">
            <button
              type="button"
              className="popup-command"
              onClick={() => onCopy?.(INSTALL_COMMAND)}
            >
              {INSTALL_COMMAND}
            </button>
          </Notice>
        </main>
      );
    case "app-off":
      return (
        <main className="vault-root popup">
          <Notice title="Vault 앱을 켜 주세요" />
        </main>
      );
    case "locked":
      return (
        <main className="vault-root popup">
          <Notice title="Vault 잠김">
            <Button kind="primary" disabled={state.unlocking} onClick={onUnlock}>
              잠금 해제
            </Button>
          </Notice>
        </main>
      );
    case "ready":
      return (
        <main className="vault-root popup">
          <header className="popup-header">
            <Glyph size={18} />
            <span className="popup-header__title">Vault</span>
            <IconButton label="잠그기" onClick={onLock}>
              <LockIcon />
            </IconButton>
          </header>
          <ListSurface>
            {state.items.map((item) => (
              <ListRow
                key={item.id}
                title={item.title}
                {...(item.subtitle === undefined ? {} : { subtitle: item.subtitle })}
                icon={
                  <Monogram
                    text={item.title}
                    background={
                      item.color ? `var(--color-item-${item.color})` : "var(--color-item-icon)"
                    }
                    foreground={
                      item.color
                        ? `var(--color-item-${item.color}-glyph)`
                        : "var(--color-item-icon-glyph)"
                    }
                  />
                }
              />
            ))}
          </ListSurface>
        </main>
      );
  }
}
