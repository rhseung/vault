import { callApproved, call } from "../../platform/native";
import { defineFeature } from "../feature";

import { codeInput, passwordInputs, setValue, usernameInput } from "./form";
import { show } from "./panels";
import {
  type Accounts,
  FILL,
  type Filled,
  LOGIN,
  type LastFilled,
  type LoginRequest,
  type Offer,
} from "./wire";

const LAST_FOR_MS = 10 * 60_000;

const lastKey = (tab: number) => `login:last:${tab}`;
const offerKey = (tab: number) => `login:offer:${tab}`;

async function sessionGet<T>(key: string): Promise<T | undefined> {
  return (await browser.storage.session.get(key))[key] as T | undefined;
}

async function background(request: LoginRequest, url: string, tab: number): Promise<unknown> {
  switch (request.action) {
    case "accounts": {
      const reply = await call("autofill.site-accounts", { url }).catch(() => undefined);
      return reply !== undefined && "ok" in reply ? reply.ok : undefined;
    }
    case "fill": {
      const reply = await callApproved("autofill.site-fill", {
        url,
        item: request.item,
        want: request.want,
      });
      if (!("ok" in reply)) {
        return undefined;
      }
      if (request.want === "login") {
        const accounts = (await background({ action: "accounts" }, url, tab)) as
          | Accounts
          | undefined;
        const title = accounts?.accounts.find((a) => a.item === request.item)?.title ?? "";
        const last: LastFilled = {
          item: request.item,
          title,
          host: new URL(url).hostname,
          at: Date.now(),
        };
        await browser.storage.session.set({ [lastKey(tab)]: last });
      }
      return reply.ok;
    }
    case "save": {
      await browser.storage.session.remove(offerKey(tab));
      const reply = await call("autofill.save-login", {
        url,
        username: request.username,
        password: request.password,
      });
      return "ok" in reply ? reply.ok : undefined;
    }
    case "offer": {
      const offer: Offer = {
        host: new URL(url).hostname,
        username: request.username,
        password: request.password,
      };
      await browser.storage.session.set({ [offerKey(tab)]: offer });
      return true;
    }
    case "pending": {
      const offer = await sessionGet<Offer>(offerKey(tab));
      await browser.storage.session.remove(offerKey(tab));
      return offer;
    }
    case "last": {
      const last = await sessionGet<LastFilled>(lastKey(tab));
      return last !== undefined && Date.now() - last.at < LAST_FOR_MS ? last : undefined;
    }
  }
}

export async function fillLogin(item: string): Promise<boolean> {
  const password = passwordInputs()[0];
  const filled = await browser.runtime.sendMessage({
    kind: LOGIN,
    request: { action: "fill", item, want: "login" },
  });
  const values = filled as Filled | undefined;
  if (values === undefined) {
    return false;
  }
  const user = password === undefined ? undefined : usernameInput(password);
  if (user !== undefined && values.user !== "") {
    setValue(user, values.user);
  }
  if (password !== undefined && values.password !== undefined) {
    setValue(password, values.password);
  }
  watchSubmit(values.user, values.password);
  return true;
}

let watching = false;
let filledWith: { user: string; password?: string } | undefined;

function capture() {
  const field = passwordInputs()[0];
  if (field === undefined || field.value === "") {
    return;
  }
  const username = usernameInput(field)?.value ?? "";
  if (
    filledWith !== undefined &&
    filledWith.user === username &&
    filledWith.password === field.value
  ) {
    return;
  }
  void browser.runtime.sendMessage({
    kind: LOGIN,
    request: { action: "offer", username, password: field.value },
  });
}

// 제출할 때 값을 적어 두고 다음 페이지에서 저장할지 묻는다. Vault가 넣은 값 그대로면 묻지 않는다.
function watchSubmit(user?: string, password?: string) {
  if (user !== undefined) {
    filledWith = { user, ...(password === undefined ? {} : { password }) };
  }
  if (watching) {
    return;
  }
  watching = true;
  document.addEventListener("submit", capture, true);
  document.addEventListener(
    "click",
    (event) => {
      const target = event.target as Element | null;
      if (
        target?.closest('button[type="submit"], input[type="submit"], button:not([type])') !== null
      ) {
        capture();
      }
    },
    true,
  );
  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key === "Enter" && event.target instanceof HTMLInputElement) {
        capture();
      }
    },
    true,
  );
}

async function content() {
  const offer = await browser.runtime.sendMessage({ kind: LOGIN, request: { action: "pending" } });
  if (offer !== undefined && offer !== null) {
    show.save(offer as Offer);
    return;
  }
  const code = codeInput();
  if (code !== undefined) {
    const last = (await browser.runtime.sendMessage({
      kind: LOGIN,
      request: { action: "last" },
    })) as LastFilled | undefined;
    if (last !== undefined) {
      show.code(last, code);
      return;
    }
  }
  if (passwordInputs().length === 0) {
    return;
  }
  watchSubmit();
  const accounts = (await browser.runtime.sendMessage({
    kind: LOGIN,
    request: { action: "accounts" },
  })) as Accounts | undefined;
  const usable = accounts?.accounts.filter((a) => a.password) ?? [];
  if (usable.length > 0) {
    show.accounts(accounts?.host ?? window.location.hostname, usable, (item) => fillLogin(item));
  }
}

export const feature = defineFeature({
  id: "login",
  background() {
    browser.runtime.onMessage.addListener((message: unknown, sender) => {
      const data = message as { kind?: string; request?: LoginRequest } | null;
      if (data?.kind !== LOGIN || data.request === undefined || sender.tab?.id === undefined) {
        return undefined;
      }
      // 주소는 페이지가 보낸 값이 아니라 브라우저가 알려 준 보낸 쪽 주소를 쓴다.
      if (sender.url === undefined) {
        return Promise.resolve(undefined);
      }
      return background(data.request, sender.url, sender.tab.id);
    });
  },
  content() {
    browser.runtime.onMessage.addListener((message: unknown) => {
      const data = message as { kind?: string; item?: string } | null;
      if (data?.kind !== FILL || data.item === undefined) {
        return undefined;
      }
      return fillLogin(data.item);
    });
    void content();
  },
});
