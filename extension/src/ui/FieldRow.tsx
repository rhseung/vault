import type { ReactNode } from "react";

type FieldRowProps = {
  label: string;
  children: ReactNode;
  actions?: ReactNode;
};

export function FieldRow({ label, children, actions }: FieldRowProps) {
  return (
    <div className="field-row">
      <div className="field-row__text">
        <span className="field-row__label">{label}</span>
        <div className="field-row__value">{children}</div>
      </div>
      {actions === undefined ? null : <div className="field-row__actions">{actions}</div>}
    </div>
  );
}

type FieldGroupProps = {
  title?: string;
  children: ReactNode;
};

export function FieldGroup({ title, children }: FieldGroupProps) {
  return (
    <section className="field-group">
      {title === undefined ? null : <h3>{title}</h3>}
      <div className="card">{children}</div>
    </section>
  );
}
