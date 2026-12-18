import type { ButtonHTMLAttributes, ReactNode } from "react";

type ButtonKind = "primary" | "secondary" | "plain" | "destructive";

type ButtonProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "className"> & {
  kind?: ButtonKind;
  children: ReactNode;
};

export function Button({ kind = "secondary", type = "button", children, ...rest }: ButtonProps) {
  return (
    <button {...rest} type={type} className={`button button--${kind}`}>
      {children}
    </button>
  );
}

type IconButtonProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "className" | "aria-label"> & {
  label: string;
  children: ReactNode;
};

export function IconButton({ label, type = "button", children, ...rest }: IconButtonProps) {
  return (
    <button {...rest} type={type} className="icon-button" aria-label={label}>
      {children}
    </button>
  );
}
