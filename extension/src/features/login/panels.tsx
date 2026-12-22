import { AccountPanel, type SiteAccount } from "../../ui/AccountPanel";
import { CodePanel } from "../../ui/CodePanel";
import { mountPanel } from "../../ui/mount";
import { SavePanel } from "../../ui/SavePanel";

import { setValue } from "./form";
import { type Filled, LOGIN, type LastFilled, type ShownOffer } from "./wire";

function accounts(site: string, list: SiteAccount[], fill: (item: string) => Promise<boolean>) {
  const panel = mountPanel();
  panel.render(
    <AccountPanel
      site={site}
      accounts={list}
      onPick={(account) => {
        panel.close();
        void fill(account.item);
      }}
      onClose={() => panel.close()}
    />,
  );
}

function save(offer: ShownOffer) {
  const panel = mountPanel();
  let name = offer.title;
  const send = (request: object) =>
    browser.runtime.sendMessage({ kind: LOGIN, request }).finally(() => panel.close());
  const render = (saving: boolean) =>
    panel.render(
      <SavePanel
        site={offer.host}
        kind="login"
        user={offer.username}
        saving={saving}
        update={offer.kind !== "new"}
        {...(offer.kind === "new"
          ? {
              name,
              onName: (value: string) => {
                name = value;
                render(saving);
              },
            }
          : { itemTitle: offer.title })}
        onSave={() => {
          render(true);
          void send({ action: "save", title: name });
        }}
        onDismiss={() => void send({ action: "dismiss" })}
        onNever={() => void send({ action: "never" })}
        onClose={() => void send({ action: "dismiss" })}
      />,
    );
  render(false);
}

function code(last: LastFilled, input: HTMLInputElement) {
  const panel = mountPanel();
  let value: { value: string; remaining: number; period: number } | undefined;
  let timer: ReturnType<typeof setInterval> | undefined;
  function onKey(event: KeyboardEvent) {
    if (event.key === "Enter" && value !== undefined) {
      event.preventDefault();
      fill();
    }
  }
  const close = () => {
    if (timer !== undefined) {
      clearInterval(timer);
    }
    window.removeEventListener("keydown", onKey, true);
    panel.close();
  };
  const fill = () => {
    if (value !== undefined) {
      setValue(input, value.value);
      close();
    }
  };
  const render = () =>
    panel.render(
      <CodePanel
        site={last.host}
        title={last.title === "" ? last.host : last.title}
        {...(value === undefined ? {} : { code: value })}
        onFill={fill}
        onClose={close}
      />,
    );
  render();
  window.addEventListener("keydown", onKey, true);
  void browser.runtime
    .sendMessage({ kind: LOGIN, request: { action: "fill", item: last.item, want: "code" } })
    .then((reply) => {
      const filled = reply as Filled | undefined;
      if (filled?.code === undefined) {
        close();
        return undefined;
      }
      const deadline = Date.now() + (filled.remaining_seconds ?? 30) * 1000;
      value = {
        value: filled.code,
        remaining: filled.remaining_seconds ?? 30,
        period: filled.period ?? 30,
      };
      render();
      timer = setInterval(() => {
        if (value === undefined) {
          return;
        }
        value = { ...value, remaining: Math.max(0, (deadline - Date.now()) / 1000) };
        render();
      }, 1000);
      return undefined;
    });
}

export const show = { accounts, save, code };
