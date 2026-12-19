import type { ReactNode } from "react";

export function ListSurface({ children }: { children: ReactNode }) {
  return (
    <div className="card list" role="listbox">
      {children}
    </div>
  );
}

type ListRowProps = {
  title: string;
  subtitle?: string;
  icon: ReactNode;
  selected?: boolean;
  onSelect?: () => void;
};

export function ListRow({ title, subtitle, icon, selected = false, onSelect }: ListRowProps) {
  return (
    <button
      type="button"
      className="list-row"
      role="option"
      aria-selected={selected}
      onClick={onSelect}
    >
      <span className="list-row__icon" aria-hidden="true">
        {icon}
      </span>
      <span className="list-row__text">
        <span className="list-row__title">{title}</span>
        {subtitle === undefined ? null : <span className="list-row__subtitle">{subtitle}</span>}
      </span>
    </button>
  );
}

type MonogramProps = {
  text: string;
  background: string;
  foreground?: string;
};

export function Monogram({ text, background, foreground = "#FFFFFF" }: MonogramProps) {
  return (
    <span
      style={{
        background,
        color: foreground,
        width: "100%",
        height: "100%",
        display: "grid",
        placeItems: "center",
      }}
    >
      {[...text][0]?.toUpperCase()}
    </span>
  );
}

type MenuRowProps = {
  title: string;
  icon?: ReactNode;
  trailing?: string;
  onSelect?: () => void;
};

export function MenuRow({ title, icon, trailing, onSelect }: MenuRowProps) {
  return (
    <button type="button" className="menu-row" role="menuitem" onClick={onSelect}>
      {icon}
      <span className="menu-row__title">{title}</span>
      {trailing === undefined ? null : <span className="menu-row__trailing">{trailing}</span>}
    </button>
  );
}
