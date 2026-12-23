import { Button } from "./Button";
import { GENERATED_TITLES, type GeneratedPassword } from "./Generated";
import { Glyph } from "./Glyph";
import { KeyIcon } from "./icons";
import { ItemIcon } from "./List";

export type MenuItem = {
  id: string;
  title: string;
  subtitle?: string;
  field?: string;
};

export type MenuState =
  | { kind: "locked"; unlocking: boolean }
  | { kind: "lookalike"; imitates: string }
  | { kind: "items"; sure: MenuItem[]; maybe: MenuItem[] }
  | { kind: "learn" }
  | { kind: "generate"; passwords: GeneratedPassword[] };

type InlineMenuProps = {
  state: MenuState;
  active: number;
  onPick?: (item: MenuItem, guessed: boolean) => void;
  onHover?: (index: number) => void;
  onUnlock?: () => void;
  onIgnore?: () => void;
  onLearn?: (save: boolean) => void;
  onGenerated?: (value: string) => void;
};

function Row({
  item,
  index,
  active,
  onPick,
  onHover,
}: {
  item: MenuItem;
  index: number;
  active: number;
  onPick: () => void;
  onHover?: (index: number) => void;
}) {
  const trailing = index === active ? "↩" : index < 9 ? `⌘${index + 1}` : undefined;
  return (
    <button
      type="button"
      className="list-row inline-menu__row"
      role="option"
      aria-selected={index === active}
      onMouseDown={(event) => event.preventDefault()}
      onMouseEnter={() => onHover?.(index)}
      onClick={onPick}
    >
      <span className="list-row__icon" aria-hidden="true">
        <ItemIcon title={item.title} />
      </span>
      <span className="list-row__text">
        <span className="list-row__title">{item.title}</span>
        {item.subtitle === undefined ? null : (
          <span className="list-row__subtitle">{item.subtitle}</span>
        )}
      </span>
      {trailing === undefined ? null : <span className="inline-menu__key">{trailing}</span>}
    </button>
  );
}

export function InlineMenu({
  state,
  active,
  onPick,
  onHover,
  onUnlock,
  onIgnore,
  onLearn,
  onGenerated,
}: InlineMenuProps) {
  switch (state.kind) {
    case "locked":
      return (
        <div className="vault-root inline-menu" role="listbox">
          <button
            type="button"
            className="menu-row inline-menu__row"
            disabled={state.unlocking}
            onMouseDown={(event) => event.preventDefault()}
            onClick={onUnlock}
          >
            <Glyph />
            <span className="menu-row__title">Vault 잠금 해제</span>
            {active === 0 ? <span className="inline-menu__key">↩</span> : null}
          </button>
        </div>
      );
    case "lookalike":
      return (
        <div className="vault-root inline-menu" role="alert">
          <div className="inline-menu__warning">
            <Glyph />
            <span>피싱 의심</span>
            <span className="inline-menu__imitates">{state.imitates}</span>
          </div>
        </div>
      );
    case "learn":
      return (
        <div className="vault-root inline-menu inline-menu--banner" role="dialog">
          <span className="inline-menu__question">이 사이트에서 다음에도 자동으로 채울까요?</span>
          <div className="inline-menu__actions">
            <Button
              kind="secondary"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onLearn?.(false)}
            >
              안 함
            </Button>
            <Button
              kind="primary"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onLearn?.(true)}
            >
              저장
            </Button>
          </div>
        </div>
      );
    case "generate":
      return (
        <div className="vault-root inline-menu" role="listbox">
          {state.passwords.map((password, index) => (
            <button
              key={password.kind}
              type="button"
              className="list-row inline-menu__row"
              role="option"
              aria-selected={index === active}
              onMouseDown={(event) => event.preventDefault()}
              onMouseEnter={() => onHover?.(index)}
              onClick={() => onGenerated?.(password.value)}
            >
              <span className="list-row__icon inline-menu__generate-icon" aria-hidden="true">
                <KeyIcon />
              </span>
              <span className="list-row__text">
                <span className="list-row__title">{GENERATED_TITLES[password.kind]}</span>
                <span className="list-row__subtitle inline-menu__password">{password.value}</span>
              </span>
              {index === active ? <span className="inline-menu__key">↩</span> : null}
            </button>
          ))}
        </div>
      );
    case "items":
      return (
        <div className="vault-root inline-menu" role="listbox">
          {state.sure.map((item, index) => (
            <Row
              key={item.id}
              item={item}
              index={index}
              active={active}
              onPick={() => onPick?.(item, false)}
              {...(onHover === undefined ? {} : { onHover })}
            />
          ))}
          {state.maybe.length === 0 ? null : (
            <span className="inline-menu__section">혹시 이것?</span>
          )}
          {state.maybe.map((item, offset) => (
            <Row
              key={`${item.id}/${item.field ?? ""}`}
              item={item}
              index={state.sure.length + offset}
              active={active}
              onPick={() => onPick?.(item, true)}
              {...(onHover === undefined ? {} : { onHover })}
            />
          ))}
          <span className="inline-menu__divider" />
          <button
            type="button"
            className="menu-row inline-menu__row"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onIgnore}
          >
            <span className="menu-row__title">이 칸에는 채우지 않기</span>
          </button>
        </div>
      );
  }
}
