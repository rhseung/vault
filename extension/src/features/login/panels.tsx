import { AccountPanel, type SiteAccount } from "../../ui/AccountPanel";
import { CodePanel } from "../../ui/CodePanel";
import { enterBelongsToPage } from "../../ui/keys";
import { exclusiveOpen, type Mounted, mountPanel, whenFree } from "../../ui/mount";
import { SavePanel } from "../../ui/SavePanel";

import { setValue } from "./form";
import {
  ask,
  type Filled,
  LOGIN,
  type LastFilled,
  type LoginRequest,
  type ShownOffer,
} from "./wire";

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

const RECHECK_MS = 1500;
const UNLOCK_WAIT_MS = 30_000;

let shown: { panel?: Mounted; answered: boolean } | undefined;

function save(first: ShownOffer) {
  if (shown !== undefined) {
    shown.answered = true;
  }
  const self: NonNullable<typeof shown> = { answered: false };
  shown = self;
  let offer = first;
  let name = offer.title;
  // 답하기 전에 패스키 패널이 덮으면 그 패널이 닫힌 뒤 다시 묻는다.
  const panel = mountPanel(() => {
    queueMicrotask(() => {
      if (!self.answered) {
        whenFree(() => {
          if (!self.answered) {
            save({ ...offer, title: name });
          }
        });
      }
    });
  });
  self.panel = panel;
  const finish = () => {
    self.answered = true;
    panel.close();
  };
  let busy = false;
  let unlockUntil = 0;
  const send = (request: LoginRequest) => ask(request).finally(() => finish());
  const change = (value: string) => {
    name = value;
    render();
  };
  const submit = async () => {
    busy = true;
    render();
    const reply = await ask<{ locked?: ShownOffer }>({ action: "save", title: name }).catch(
      () => undefined,
    );
    if (reply?.locked === undefined) {
      finish();
      return;
    }
    offer = reply.locked;
    busy = false;
    render();
    void recheck();
  };
  const unlock = () => {
    unlockUntil = Date.now() + UNLOCK_WAIT_MS;
    render();
    void ask({ action: "unlock" });
  };
  const render = () => {
    const locked = offer.kind === "locked";
    panel.render(
      <SavePanel
        site={offer.host}
        kind="login"
        user={offer.username}
        saving={busy || (locked && Date.now() < unlockUntil)}
        update={offer.kind === "update" || offer.kind === "finish"}
        {...(offer.kind === "new" ? { name, onName: change } : {})}
        {...(offer.kind === "update" || offer.kind === "finish" ? { itemTitle: offer.title } : {})}
        {...(locked ? { onUnlock: unlock } : { onNever: () => void send({ action: "never" }) })}
        onSave={() => void submit()}
        onDismiss={() => void send({ action: "dismiss" })}
        onClose={() => void send({ action: "dismiss" })}
      />,
    );
  };
  // 잠금은 이 버튼이 아니라 맥 앱에서 풀 수도 있어, 풀릴 때까지 보고 있다가 저장할 것인지 맞춰 본다.
  const recheck = async (): Promise<void> => {
    await new Promise((done) => setTimeout(done, RECHECK_MS));
    if (!panel.isOpen() || offer.kind !== "locked") {
      return undefined;
    }
    if (document.visibilityState === "visible") {
      const next = await ask<ShownOffer>({ action: "recheck" });
      if (!panel.isOpen()) {
        return undefined;
      }
      if (next === undefined) {
        finish();
        return undefined;
      }
      if (next.kind !== "locked") {
        name = next.title;
      }
      offer = next;
      render();
    }
    return recheck();
  };
  render();
  if (offer.kind === "locked") {
    void recheck();
  }
}

// 다시 제출하면 떠 있거나 패스키 패널 뒤에서 기다리는 저장 배너를 답 없이 거둔다.
function dropSave() {
  if (shown !== undefined) {
    shown.answered = true;
    shown.panel?.close();
  }
}

// 저장을 묻고 있거나 패스키 패널이 떠 있어 다른 패널로 덮으면 안 되는지.
const saving = () => shown?.panel?.isOpen() === true || exclusiveOpen();

function code(last: LastFilled, input: HTMLInputElement) {
  // 다른 패널이 덮어 닫을 때도 타이머와 키 리스너를 거둔다.
  const panel = mountPanel(() => {
    clearInterval(timer);
    window.removeEventListener("keydown", onKey, true);
  });
  let value: { value: string; remaining: number; period: number } | undefined;
  let timer: ReturnType<typeof setInterval> | undefined;
  function onKey(event: KeyboardEvent) {
    if (event.key === "Enter" && value !== undefined && !enterBelongsToPage(event)) {
      event.preventDefault();
      fill();
    }
  }
  const close = () => panel.close();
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
      if (!panel.isOpen()) {
        return undefined;
      }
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

export const show = {
  accounts,
  save: (offer: ShownOffer) => whenFree(() => save(offer)),
  saving,
  dropSave,
  code,
};
