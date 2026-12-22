import { type ReactNode, useState } from "react";

import { accountKinds, type SiteAccount } from "./AccountPanel";
import { Button, IconButton } from "./Button";
import { GENERATED_TITLES, type GeneratedPassword } from "./Generated";
import { Glyph } from "./Glyph";
import {
  CardIcon,
  CodeIcon,
  IdIcon,
  KeyIcon,
  LockIcon,
  QrIcon,
  SearchIcon,
  TimerIcon,
} from "./icons";
import { ItemIcon } from "./List";
import { CountdownRing, groupedCode } from "./Panel";
import { Toast } from "./Toast";

export type PopupItem = {
  id: string;
  type: string;
  title: string;
  subtitle?: string;
  updated_ms?: number;
  color?: string | null;
};

export type PopupField = { id: string; label: string };

export type PopupCode = { value: string; remaining: number; period: number };

export type PopupState =
  | { kind: "loading" }
  | { kind: "no-host" }
  | { kind: "app-off" }
  | { kind: "locked"; unlocking: boolean }
  | {
      kind: "ready";
      host: string;
      accounts: SiteAccount[];
      items: PopupItem[];
      fields?: Record<string, PopupField[]>;
      code?: PopupCode;
      toast?: string;
      generated?: GeneratedPassword[];
    };

export type PopupTab = "site" | "identity" | "card" | "dev";

export const TABS: { id: PopupTab; title: string; types: string[] }[] = [
  { id: "site", title: "이 사이트", types: [] },
  {
    id: "identity",
    title: "신분",
    types: ["identity", "passport", "drivers-license", "resident-card"],
  },
  { id: "card", title: "카드", types: ["card", "bank-account"] },
  {
    id: "dev",
    title: "개발",
    types: ["api-token", "database", "env-bundle", "ssh-key", "software-license"],
  },
];

type PopupViewProps = {
  state: PopupState;
  tab?: PopupTab;
  query?: string;
  onTab?: (tab: PopupTab) => void;
  onQuery?: (query: string) => void;
  onUnlock?: () => void;
  onLock?: () => void;
  onCopy?: (text: string) => void;
  onFill?: (item: string) => void;
  onCode?: () => void;
  onScan?: () => void;
  onGenerate?: () => void;
  onCloseGenerator?: () => void;
  onCopyField?: (item: string, field: PopupField) => void;
};

function Generator({
  passwords,
  onCopy,
  onGenerate,
  onClose,
}: {
  passwords: GeneratedPassword[];
  onCopy?: (text: string) => void;
  onGenerate?: () => void;
  onClose?: () => void;
}) {
  const [kind, setKind] = useState<GeneratedPassword["kind"]>("strong");
  const chosen = passwords.find((p) => p.kind === kind) ?? passwords[0];
  return (
    <section className="popup-generator" aria-label="비밀번호 만들기">
      <div className="segmented" role="tablist">
        {passwords.map((password) => (
          <button
            key={password.kind}
            type="button"
            role="tab"
            aria-selected={password.kind === chosen?.kind}
            onClick={() => setKind(password.kind)}
          >
            {GENERATED_TITLES[password.kind]}
          </button>
        ))}
      </div>
      <p className="popup-generator__value">{chosen?.value}</p>
      <div className="popup-generator__actions">
        <Button kind="secondary" onClick={onClose}>
          닫기
        </Button>
        <span className="popup-footer__spacer" />
        <Button kind="secondary" onClick={onGenerate}>
          다시 만들기
        </Button>
        <Button kind="primary" onClick={() => chosen && onCopy?.(chosen.value)}>
          복사
        </Button>
      </div>
    </section>
  );
}

export const INSTALL_COMMAND = "vault browser install";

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

function typeIcon(type: string) {
  if (TABS[1]?.types.includes(type)) {
    return <IdIcon />;
  }
  if (TABS[2]?.types.includes(type)) {
    return <CardIcon />;
  }
  return <CodeIcon />;
}

function Row({
  title,
  subtitle,
  icon,
  selected = false,
  trailing,
  onSelect,
}: {
  title: string;
  subtitle?: string | undefined;
  icon: ReactNode;
  selected?: boolean;
  trailing?: ReactNode;
  onSelect?: (() => void) | undefined;
}) {
  return (
    <div className="list-row" role="option" aria-selected={selected}>
      <button type="button" className="list-row__main" onClick={onSelect}>
        <span className="list-row__icon" aria-hidden="true">
          {icon}
        </span>
        <span className="list-row__text">
          <span className="list-row__title">{title}</span>
          {subtitle === undefined ? null : <span className="list-row__subtitle">{subtitle}</span>}
        </span>
      </button>
      {trailing}
    </div>
  );
}

// 칸 값은 누를 때 맥에서 Touch ID를 거쳐 받는다. 목록에는 이름만 있다.
function Fields({
  item,
  fields,
  onCopyField,
}: {
  item: string;
  fields: PopupField[] | undefined;
  onCopyField: ((item: string, field: PopupField) => void) | undefined;
}) {
  if (fields === undefined || fields.length === 0) {
    return null;
  }
  return (
    <div className="popup-fields">
      {fields.map((field) => (
        <button
          key={field.id}
          type="button"
          className="chip popup-fields__chip"
          onClick={() => onCopyField?.(item, field)}
        >
          {field.label}
        </button>
      ))}
    </div>
  );
}

const matches = (query: string, ...texts: (string | undefined)[]) =>
  query === "" || texts.some((text) => text?.toLowerCase().includes(query.toLowerCase()));

function Ready({
  state,
  tab,
  query,
  onFill,
  onCode,
  onCopyField,
}: {
  state: Extract<PopupState, { kind: "ready" }>;
  tab: PopupTab;
  query: string;
  onFill?: (item: string) => void;
  onCode?: () => void;
  onCopyField?: (item: string, field: PopupField) => void;
}) {
  const [selected, setSelected] = useState(0);
  const [opened, setOpened] = useState<string>();
  const fieldsOf = (id: string) => state.fields?.[id];
  const accounts = state.accounts.filter((a) => matches(query, a.user, a.title));
  const withCode = accounts.find((a) => a.code);
  const types = TABS.find((t) => t.id === tab)?.types ?? [];
  const items = state.items.filter((item) => matches(query, item.title, item.subtitle));
  const listed =
    tab === "site"
      ? items.toSorted((a, b) => (b.updated_ms ?? 0) - (a.updated_ms ?? 0)).slice(0, 4)
      : items.filter((item) => types.includes(item.type));

  return (
    <div className="list" role="listbox">
      {tab === "site" && accounts.length > 0 ? (
        <>
          <h2 className="popup-section">{state.host}</h2>
          {accounts.map((account, index) => (
            <div key={account.item} className="popup-entry">
              <Row
                title={account.user === "" ? account.title : account.user}
                subtitle={accountKinds(account)}
                icon={
                  <ItemIcon
                    title={account.user === "" ? account.title : account.user}
                    color={account.color}
                  />
                }
                selected={index === selected}
                onSelect={() => setSelected(index)}
                trailing={
                  index === selected && account.password ? (
                    <Button kind="primary" onClick={() => onFill?.(account.item)}>
                      채우기
                    </Button>
                  ) : undefined
                }
              />
              {index === selected ? (
                <Fields
                  item={account.item}
                  fields={fieldsOf(account.item)}
                  onCopyField={onCopyField}
                />
              ) : null}
            </div>
          ))}
          {withCode === undefined ? null : (
            <Row
              title="인증 코드"
              subtitle={state.code === undefined ? undefined : groupedCode(state.code.value)}
              icon={<ItemIcon title="" color={withCode.color} symbol={<TimerIcon />} />}
              onSelect={onCode}
              trailing={
                state.code === undefined ? undefined : (
                  <CountdownRing remaining={state.code.remaining} period={state.code.period} />
                )
              }
            />
          )}
        </>
      ) : null}
      {listed.length > 0 ? (
        <>
          {tab === "site" ? <h2 className="popup-section">최근</h2> : null}
          {listed.map((item) => (
            <div key={item.id} className="popup-entry">
              <Row
                title={item.title}
                subtitle={item.subtitle}
                icon={
                  <ItemIcon
                    title={item.title}
                    color={item.color}
                    {...(item.type === "login" ? {} : { symbol: typeIcon(item.type) })}
                  />
                }
                selected={item.id === opened}
                onSelect={() => setOpened(item.id === opened ? undefined : item.id)}
              />
              {item.id === opened ? (
                <Fields item={item.id} fields={fieldsOf(item.id)} onCopyField={onCopyField} />
              ) : null}
            </div>
          ))}
        </>
      ) : null}
    </div>
  );
}

export function PopupView({
  state,
  tab = "site",
  query = "",
  onTab,
  onQuery,
  onUnlock,
  onLock,
  onCopy,
  onFill,
  onCode,
  onScan,
  onGenerate,
  onCloseGenerator,
  onCopyField,
}: PopupViewProps) {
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
          <label className="popup-search">
            <SearchIcon />
            <input
              type="search"
              placeholder="검색"
              value={query}
              onChange={(event) => onQuery?.(event.target.value)}
              // oxlint-disable-next-line jsx-a11y/no-autofocus -- 팝업을 열면 바로 검색한다.
              autoFocus
            />
          </label>
          <div className="segmented" role="tablist">
            {TABS.map((item) => (
              <button
                key={item.id}
                type="button"
                role="tab"
                aria-selected={item.id === tab}
                onClick={() => onTab?.(item.id)}
              >
                {item.title}
              </button>
            ))}
          </div>
          {state.generated === undefined ? (
            <Ready
              state={state}
              tab={tab}
              query={query}
              {...(onFill === undefined ? {} : { onFill })}
              {...(onCode === undefined ? {} : { onCode })}
              {...(onCopyField === undefined ? {} : { onCopyField })}
            />
          ) : (
            <Generator
              passwords={state.generated}
              {...(onCopy === undefined ? {} : { onCopy })}
              {...(onGenerate === undefined ? {} : { onGenerate })}
              {...(onCloseGenerator === undefined ? {} : { onClose: onCloseGenerator })}
            />
          )}
          <footer className="popup-footer">
            <IconButton label="화면 QR 읽기" onClick={onScan}>
              <QrIcon />
            </IconButton>
            <IconButton label="비밀번호 만들기" onClick={onGenerate}>
              <KeyIcon />
            </IconButton>
            <span className="popup-footer__spacer" />
            <IconButton label="잠그기" onClick={onLock}>
              <LockIcon />
            </IconButton>
          </footer>
          {state.toast === undefined ? null : (
            <div className="popup-toast">
              <Toast message={state.toast} />
            </div>
          )}
        </main>
      );
  }
}
