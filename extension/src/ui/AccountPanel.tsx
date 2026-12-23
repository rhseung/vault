import { useEffect, useState } from "react";

import { enterBelongsToPage } from "./keys";
import { ItemIcon } from "./List";
import { KeyCap, Panel } from "./Panel";

export type SiteAccount = {
  item: string;
  title: string;
  user: string;
  passkey: boolean;
  password: boolean;
  code: boolean;
  color?: string | null;
};

export function accountKinds(account: SiteAccount): string {
  return [
    account.passkey ? "패스키" : undefined,
    account.password ? "비밀번호" : undefined,
    account.code ? "코드" : undefined,
  ]
    .filter((kind) => kind !== undefined)
    .join(", ");
}

type AccountPanelProps = {
  site: string;
  accounts: SiteAccount[];
  onPick: (account: SiteAccount) => void;
  onClose: () => void;
};

export function AccountPanel({ site, accounts, onPick, onClose }: AccountPanelProps) {
  const [selected, setSelected] = useState(0);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const digit = Number(event.key);
      if (event.metaKey && digit >= 1 && digit <= Math.min(9, accounts.length)) {
        event.preventDefault();
        onPick(accounts[digit - 1] as SiteAccount);
      } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : -1;
        setSelected((index) => (index + step + accounts.length) % accounts.length);
      } else if (
        event.key === "Enter" &&
        accounts[selected] !== undefined &&
        !enterBelongsToPage(event)
      ) {
        event.preventDefault();
        onPick(accounts[selected]);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [accounts, selected, onPick]);

  return (
    <Panel title={`${site} 계정`} site={site} onClose={onClose}>
      <div className="list" role="listbox">
        {accounts.map((account, index) => (
          <button
            key={account.item}
            type="button"
            className="list-row"
            role="option"
            aria-selected={index === selected}
            onMouseEnter={() => setSelected(index)}
            onClick={() => onPick(account)}
          >
            <span className="list-row__icon" aria-hidden="true">
              <ItemIcon
                title={account.user === "" ? account.title : account.user}
                color={account.color}
              />
            </span>
            <span className="list-row__text">
              <span className="list-row__title">
                {account.user === "" ? account.title : account.user}
              </span>
              <span className="list-row__subtitle">{accountKinds(account)}</span>
            </span>
            {index < 9 ? <KeyCap text={index === selected ? "↩" : `⌘${index + 1}`} /> : null}
          </button>
        ))}
      </div>
    </Panel>
  );
}
