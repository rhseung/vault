import { callApproved, call } from "../../platform/native";
import { readSettings } from "../../platform/settings";
import { defineFeature } from "../feature";

import {
  codeInput,
  identifierInput,
  passwordInputs,
  setValue,
  submitAfterFill,
  usernameInput,
} from "./form";
import { show } from "./panels";
import {
  type Accounts,
  FILL,
  type Filled,
  type Identifier,
  LOGIN,
  type LastFilled,
  type LoginRequest,
  type Offer,
  type ShownOffer,
} from "./wire";

const LAST_FOR_MS = 10 * 60_000;

const lastKey = (tab: number) => `login:last:${tab}`;
const offerKey = (tab: number) => `login:offer:${tab}`;
// 배너에 띄운 제안. 저장할 때 페이지가 보낸 값이 아니라 이것을 쓴다.
const shownKey = (tab: number) => `login:shown:${tab}`;
const identifierKey = (tab: number) => `login:identifier:${tab}`;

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
      const offer = await sessionGet<Offer>(shownKey(tab));
      await browser.storage.session.remove([offerKey(tab), shownKey(tab)]);
      if (offer === undefined) {
        return undefined;
      }
      // 배너는 로그인 뒤 넘어간 페이지에 뜨므로 로그인한 페이지 주소로 저장한다.
      const reply = await call("autofill.save-login", {
        url: offer.url,
        username: offer.username,
        password: offer.password,
        title: request.title.trim() === "" ? offer.title : request.title.trim(),
        ...(offer.item === undefined ? {} : { item: offer.item }),
      });
      return "ok" in reply ? reply.ok : undefined;
    }
    case "never": {
      const offer = await sessionGet<Offer>(shownKey(tab));
      await browser.storage.session.remove([offerKey(tab), shownKey(tab)]);
      const reply = await call("autofill.never-save", {
        host: offer?.host ?? new URL(url).hostname,
      });
      return "ok" in reply;
    }
    case "offer": {
      if (!(await readSettings()).saveOffer) {
        return false;
      }
      // 이미 저장된 값인지는 맥 앱이 맞춰 보고, 물어볼 것만 다음 페이지로 넘긴다.
      const password = request.newPassword ?? request.password;
      const reply = await call("autofill.save-offer", {
        url,
        username: request.username,
        password: request.password,
        ...(request.newPassword === undefined ? {} : { new_password: request.newPassword }),
      }).catch(() => undefined);
      const decided =
        reply !== undefined && "ok" in reply
          ? (reply.ok as { offer: string; item?: string; title: string })
          : undefined;
      if (decided === undefined || decided.offer === "nothing") {
        // 앞서 틀린 비밀번호로 남긴 제안이 다음 페이지에 뜨지 않게 지운다.
        await browser.storage.session.remove(offerKey(tab));
        return false;
      }
      const offer: Offer = {
        host: new URL(url).hostname,
        url,
        username: request.username,
        password,
        kind: decided.offer as Offer["kind"],
        title: decided.title,
        ...(decided.item === undefined ? {} : { item: decided.item }),
      };
      await browser.storage.session.set({ [offerKey(tab)]: offer });
      return true;
    }
    case "pending": {
      const offer = await sessionGet<Offer>(offerKey(tab));
      // 새 페이지에서는 앞서 띄운 제안을 버린다. 배너를 그냥 두고 넘어간 비밀번호가 남지 않게 한다.
      await browser.storage.session.remove([offerKey(tab), shownKey(tab)]);
      if (offer === undefined) {
        return undefined;
      }
      await browser.storage.session.set({ [shownKey(tab)]: offer });
      const { password: _hidden, ...shown } = offer;
      return shown;
    }
    case "dismiss": {
      await browser.storage.session.remove([offerKey(tab), shownKey(tab)]);
      return true;
    }
    case "last": {
      const last = await sessionGet<LastFilled>(lastKey(tab));
      return last !== undefined && Date.now() - last.at < LAST_FOR_MS ? last : undefined;
    }
    case "identifier": {
      const entry: Identifier = {
        host: new URL(url).hostname,
        username: request.username,
        at: Date.now(),
      };
      await browser.storage.session.set({ [identifierKey(tab)]: entry });
      return true;
    }
    case "identifier-get": {
      const entry = await sessionGet<Identifier>(identifierKey(tab));
      const fresh = entry !== undefined && Date.now() - entry.at < LAST_FOR_MS;
      return fresh && entry.host === new URL(url).hostname ? entry.username : undefined;
    }
  }
}

export async function fillLogin(item: string): Promise<boolean> {
  const password = passwordInputs()[0];
  const identifier = password === undefined ? identifierInput() : undefined;
  const filled = await browser.runtime.sendMessage({
    kind: LOGIN,
    request: { action: "fill", item, want: "login" },
  });
  const values = filled as Filled | undefined;
  if (values === undefined) {
    return false;
  }
  const user = password === undefined ? identifier : usernameInput(password);
  if (user !== undefined && values.user !== "") {
    setValue(user, values.user);
  }
  if (password !== undefined && values.password !== undefined) {
    setValue(password, values.password);
  }
  watchSubmit(values.user, values.password);
  const onlyPassword =
    password !== undefined &&
    passwordInputs().filter((input) => input.form === password.form).length === 1;
  if (values.submit === true && onlyPassword && values.password !== undefined) {
    submitAfterFill(password, remembered !== undefined);
  }
  return true;
}

let watching = false;
let filledWith: { user: string; password?: string } | undefined;
// 두 화면 로그인에서 앞 화면에 적은 아이디. 비밀번호 화면에는 아이디 칸이 없다.
let remembered: string | undefined;

function capture() {
  const inputs = passwordInputs();
  const code = codeInput();
  const first = inputs.find((input) => input !== code && input.value !== "");
  // 같은 폼의 칸만 본다. 일회용 코드나 PIN을 password 칸으로 받는 폼이 있어 코드 칸은 뺀다.
  const fields = inputs.filter(
    (input) => input !== code && input.value !== "" && input.form === first?.form,
  );
  const field = fields[0];
  if (inputs.length === 0) {
    const identifier = identifierInput();
    if (identifier !== undefined && identifier.value !== "") {
      void browser.runtime.sendMessage({
        kind: LOGIN,
        request: { action: "identifier", username: identifier.value },
      });
    }
    return;
  }
  if (field === undefined) {
    return;
  }
  const username = usernameInput(field)?.value || remembered || "";
  // 칸이 셋이면 현재, 새, 확인 칸이고 새 값과 확인이 같을 때만 새 비밀번호로 본다.
  // 칸이 둘뿐이면 변경 폼이라는 표시(new-password, 이름에 new)가 있을 때만 둘째를 새 비밀번호로 본다.
  const [current, next, confirm] = fields.map((f) => f.value);
  const marked =
    fields[1] !== undefined &&
    /new/i.test(`${fields[1].autocomplete} ${fields[1].name} ${fields[1].id}`);
  const newPassword =
    next !== undefined && next !== current && (confirm === undefined ? marked : confirm === next)
      ? next
      : undefined;
  if (
    newPassword === undefined &&
    filledWith !== undefined &&
    filledWith.user === username &&
    filledWith.password === field.value
  ) {
    // 앞서 틀린 비밀번호로 남긴 제안이 Vault 값으로 로그인한 다음 페이지에 뜨지 않게 지운다.
    void browser.runtime.sendMessage({ kind: LOGIN, request: { action: "dismiss" } });
    return;
  }
  void browser.runtime.sendMessage({
    kind: LOGIN,
    request: {
      action: "offer",
      username,
      password: field.value,
      ...(newPassword === undefined ? {} : { newPassword }),
    },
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

const ask = (request: LoginRequest) => browser.runtime.sendMessage({ kind: LOGIN, request });

// 같은 입력란으로 두 번 묻지 않는다. 화면이 바뀌어 새 입력란이 생기면 다시 묻는다.
const seen = new WeakSet<HTMLInputElement>();

async function scan() {
  const settings = await readSettings();
  const code = codeInput();
  if (settings.codePanel && code !== undefined && !seen.has(code)) {
    seen.add(code);
    const last = (await ask({ action: "last" })) as LastFilled | undefined;
    if (last !== undefined) {
      show.code(last, code);
      return;
    }
  }
  const password = passwordInputs()[0];
  const identifier = password === undefined ? identifierInput() : undefined;
  const target = password ?? identifier;
  if (target === undefined || seen.has(target)) {
    return;
  }
  seen.add(target);
  watchSubmit();
  if (password !== undefined && usernameInput(password) === undefined) {
    remembered = (await ask({ action: "identifier-get" })) as string | undefined;
  }
  const accounts = (await ask({ action: "accounts" })) as Accounts | undefined;
  const usable = accounts?.accounts.filter((a) => a.password) ?? [];
  const same = usable.filter((a) => remembered !== undefined && a.user === remembered);
  const shown = same.length > 0 ? same : usable;
  if (settings.accountPanel && shown.length > 0) {
    show.accounts(accounts?.host ?? window.location.hostname, shown, (item) => fillLogin(item));
  }
}

// 단일 페이지 앱은 폼을 나중에 그리거나 화면을 바꿔 새 폼을 그린다.
function observe() {
  let timer: ReturnType<typeof setTimeout> | undefined;
  new MutationObserver(() => {
    clearTimeout(timer);
    timer = setTimeout(() => void scan(), 300);
  }).observe(document.documentElement, { childList: true, subtree: true });
}

async function content() {
  // 저장 제안은 탭에 하나라 맨 위 프레임만 띄운다.
  if (window === window.top) {
    const offer = await ask({ action: "pending" });
    if (offer !== undefined && offer !== null) {
      show.save(offer as ShownOffer);
      return;
    }
  }
  await scan();
  observe();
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
    browser.tabs.onRemoved.addListener((tab) => {
      void browser.storage.session.remove([offerKey(tab), shownKey(tab)]);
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
