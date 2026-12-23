import { callApproved, call, status } from "../../platform/native";
import { readSettings } from "../../platform/settings";
import { defineFeature } from "../feature";

import {
  abandons,
  codeInput,
  formGone,
  identifierInput,
  passwordInputs,
  setValue,
  submitAfterFill,
  submits,
  usernameInput,
} from "./form";
import { show } from "./panels";
import {
  type Accounts,
  ask,
  FILL,
  type Filled,
  type Identifier,
  LOGIN,
  type LastFilled,
  type LoginRequest,
  type Offer,
  SHOW_OFFER,
  type ShownOffer,
} from "./wire";

const LAST_FOR_MS = 10 * 60_000;
const LOCKED_FOR_MINUTES = 10;
const SETTLED_FOR_MS = 10_000;

const lastKey = (tab: number) => `login:last:${tab}`;
const offerKey = (tab: number) => `login:offer:${tab}`;
// 배너에 띄운 제안. 저장할 때 페이지가 보낸 값이 아니라 이것을 쓴다.
const shownKey = (tab: number) => `login:shown:${tab}`;
const identifierKey = (tab: number) => `login:identifier:${tab}`;

async function sessionGet<T>(key: string): Promise<T | undefined> {
  return (await browser.storage.session.get(key))[key] as T | undefined;
}

// 제출을 맞춰 보는 동안 다음 페이지가 먼저 물으면 답이 나올 때까지 기다린다.
const offering = new Map<number, Promise<unknown>>();

const expiry = (tab: number) => `login:locked:${tab}`;

const withoutPassword = ({ password: _p, newPassword: _n, ...shown }: Offer): ShownOffer => shown;

async function forget(tab: number) {
  await browser.storage.session.remove([offerKey(tab), shownKey(tab)]);
}

// 잠긴 동안 받은 비밀번호는 메모리(storage.session)에만 두고, 묻지 못한 채 시간이 지나면 지운다.
async function hold(key: string, tab: number, offer: Offer) {
  await browser.storage.session.set({ [key]: offer });
  if (offer.kind === "locked") {
    await browser.alarms.create(expiry(tab), { delayInMinutes: LOCKED_FOR_MINUTES });
  }
}

async function expire(name: string) {
  const tab = Number(/^login:locked:(\d+)$/.exec(name)?.[1] ?? Number.NaN);
  if (Number.isNaN(tab)) {
    return;
  }
  const keys = [offerKey(tab), shownKey(tab)];
  const offers = await Promise.all(keys.map((key) => sessionGet<Offer>(key)));
  await browser.storage.session.remove(keys.filter((_, i) => offers[i]?.kind === "locked"));
}

type Submitted = Pick<Offer, "url" | "username" | "password" | "newPassword">;

// 이미 저장된 값인지는 맥 앱이 맞춰 본다. 잠겨 있으면 풀린 뒤 다시 맞춰 보도록 locked로 남긴다.
async function decide(submitted: Submitted): Promise<Offer | undefined> {
  const { url, username, password, newPassword } = submitted;
  const host = new URL(url).hostname;
  const reply = await call("autofill.save-offer", {
    url,
    username,
    password,
    ...(newPassword === undefined ? {} : { new_password: newPassword }),
  }).catch(() => undefined);
  const base = {
    host,
    url,
    username,
    password,
    ...(newPassword === undefined ? {} : { newPassword }),
  };
  if (reply !== undefined && "error" in reply && reply.error.code === "locked") {
    return { ...base, kind: "locked", title: host };
  }
  if (reply === undefined || !("ok" in reply)) {
    return undefined;
  }
  const decided = reply.ok as { offer: string; item?: string; title: string };
  if (decided.offer === "nothing") {
    return undefined;
  }
  return {
    ...base,
    kind: decided.offer as Offer["kind"],
    title: decided.title,
    ...(decided.item === undefined ? {} : { item: decided.item }),
  };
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
      await forget(tab);
      if (offer === undefined) {
        return undefined;
      }
      // 배너는 로그인 뒤 넘어간 페이지에 뜨므로 로그인한 페이지 주소로 저장한다.
      const reply = await call("autofill.save-login", {
        url: offer.url,
        username: offer.username,
        password: offer.newPassword ?? offer.password,
        title: request.title.trim() === "" ? offer.title : request.title.trim(),
        ...(offer.item === undefined ? {} : { item: offer.item }),
      });
      if ("error" in reply && reply.error.code === "locked") {
        // 배너를 보는 사이에 잠겼으면 버리지 않고 잠금 해제를 다시 묻는다.
        const { item: _item, ...rest } = offer;
        const locked: Offer = { ...rest, kind: "locked" };
        await hold(shownKey(tab), tab, locked);
        return { locked: withoutPassword(locked) };
      }
      return "ok" in reply ? reply.ok : undefined;
    }
    case "never": {
      const offer = await sessionGet<Offer>(shownKey(tab));
      await forget(tab);
      const reply = await call("autofill.never-save", {
        host: offer?.host ?? new URL(url).hostname,
      });
      return "ok" in reply;
    }
    case "offer": {
      if (!(await readSettings()).saveOffer) {
        return false;
      }
      const offer = await decide({ url, ...request });
      if (offer === undefined) {
        // 앞서 틀린 비밀번호로 남긴 제안이 다음 페이지에 뜨지 않게 지운다.
        await browser.storage.session.remove(offerKey(tab));
        return false;
      }
      await hold(offerKey(tab), tab, offer);
      return true;
    }
    case "pending": {
      await offering.get(tab);
      const waiting = await sessionGet<Offer>(offerKey(tab));
      const shown = await sessionGet<Offer>(shownKey(tab));
      // 새 페이지에서는 앞서 띄운 제안을 버린다. 배너를 그냥 두고 넘어간 비밀번호가 남지 않게 한다.
      // 폼을 먼저 치우고 곧바로 페이지를 옮기는 사이트에서는 방금 띄운 배너가 함께 사라지므로 이어서 띄운다.
      const just =
        shown?.settledAt !== undefined && Date.now() - shown.settledAt < SETTLED_FOR_MS
          ? shown
          : undefined;
      await forget(tab);
      const picked = waiting ?? just;
      if (picked === undefined) {
        return undefined;
      }
      const { settledAt: _at, ...offer } = picked;
      await browser.storage.session.set({ [shownKey(tab)]: offer });
      return withoutPassword(offer);
    }
    case "settled": {
      await offering.get(tab);
      const waiting = await sessionGet<Offer>(offerKey(tab));
      if (waiting === undefined) {
        return false;
      }
      const offer: Offer = { ...waiting, settledAt: Date.now() };
      await forget(tab);
      await browser.storage.session.set({ [shownKey(tab)]: offer });
      // 그새 페이지를 옮기고 있으면 받을 곳이 없다. 다음 페이지가 pending으로 이어 받는다.
      return browser.tabs
        .sendMessage(tab, { kind: SHOW_OFFER, offer: withoutPassword(offer) }, { frameId: 0 })
        .then(() => true)
        .catch(() => false);
    }
    case "unlock": {
      await call("daemon.unlock").catch(() => undefined);
      return true;
    }
    case "recheck": {
      const held = await sessionGet<Offer>(shownKey(tab));
      if (held === undefined || held.kind !== "locked" || (await status()) !== "ready") {
        return held === undefined ? undefined : withoutPassword(held);
      }
      const offer = await decide(held);
      if ((await sessionGet<Offer>(shownKey(tab))) === undefined) {
        // 맞춰 보는 사이에 배너를 닫았으면 비밀번호를 다시 적어 두지 않는다.
        return undefined;
      }
      if (offer === undefined) {
        await browser.storage.session.remove(shownKey(tab));
        return undefined;
      }
      if (offer.kind !== "locked") {
        await browser.storage.session.set({ [shownKey(tab)]: offer });
      }
      return withoutPassword(offer);
    }
    case "dismiss": {
      await offering.get(tab);
      await forget(tab);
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
  clearInterval(settling);
  submitted = true;
  const attempt = ++attempts;
  void ask({
    action: "offer",
    username,
    password: field.value,
    ...(newPassword === undefined ? {} : { newPassword }),
  }).then((offered) => {
    if (attempt !== attempts || !submitted) {
      return undefined;
    }
    if (offered === true) {
      settle();
    } else {
      submitted = false;
    }
    return undefined;
  });
}

const SETTLE_EVERY_MS = 400;
let settling: ReturnType<typeof setInterval> | undefined;
// 제출한 뒤 결과를 기다리는 중인지. 답이 늦게 온 앞 제출은 attempts로 가려낸다.
let submitted = false;
let attempts = 0;

// 틀린 비밀번호로 제출한 뒤 취소하거나 비밀번호 찾기로 가도 칸이 사라진다. 로그인한 것으로 보지 않게 제안을 지운다.
function abandon() {
  if (!submitted) {
    return;
  }
  submitted = false;
  clearInterval(settling);
  void ask({ action: "dismiss" });
}

// 페이지를 새로 열지 않는 사이트에서는 비밀번호 칸이 사라진 것을 로그인이 끝난 신호로 본다.
// 폼을 다시 그리는 사이 잠깐 없어지는 일이 있어 두 번 이어서 없을 때만 묻는다.
function settle() {
  clearInterval(settling);
  const until = Date.now() + LAST_FOR_MS;
  let gone = 0;
  settling = setInterval(() => {
    gone = formGone() ? gone + 1 : 0;
    if (gone >= 2) {
      void ask({ action: "settled" });
    }
    if (gone >= 2 || Date.now() > until) {
      submitted = false;
      clearInterval(settling);
    }
  }, SETTLE_EVERY_MS);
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
      if (submits(event.target)) {
        capture();
      } else if (abandons(event)) {
        abandon();
      }
    },
    true,
  );
  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key === "Escape") {
        abandon();
      }
      if (event.key === "Enter" && event.target instanceof HTMLInputElement) {
        capture();
      }
    },
    true,
  );
}

// 같은 입력란으로 두 번 묻지 않는다. 화면이 바뀌어 새 입력란이 생기면 다시 묻는다.
const seen = new WeakSet<HTMLInputElement>();

async function recall(password: HTMLInputElement | undefined) {
  if (password !== undefined && usernameInput(password) === undefined) {
    remembered = (await ask({ action: "identifier-get" })) as string | undefined;
  }
}

async function scan() {
  // 패널은 하나뿐이라 저장을 묻는 동안에는 다른 패널로 덮지 않는다. 틀린 비밀번호를 고쳐 다시 보내는 것은 계속 본다.
  if (show.saving()) {
    if (passwordInputs().length > 0 || identifierInput() !== undefined) {
      watchSubmit();
      await recall(passwordInputs()[0]);
    }
    return;
  }
  const settings = await readSettings();
  const code = codeInput();
  if (settings.codePanel && code !== undefined && !seen.has(code)) {
    seen.add(code);
    const last = (await ask({ action: "last" })) as LastFilled | undefined;
    if (last !== undefined) {
      // 묻는 사이에 저장 배너가 떴으면 덮지 않고 다음 변화 때 다시 본다.
      if (show.saving()) {
        seen.delete(code);
        return;
      }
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
  await recall(password);
  const accounts = (await ask({ action: "accounts" })) as Accounts | undefined;
  const usable = accounts?.accounts.filter((a) => a.password) ?? [];
  const same = usable.filter((a) => remembered !== undefined && a.user === remembered);
  const shown = same.length > 0 ? same : usable;
  if (show.saving()) {
    seen.delete(target);
    return;
  }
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
    if (offer !== undefined) {
      show.save(offer as ShownOffer);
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
      const tab = sender.tab.id;
      const answer = background(data.request, sender.url, tab);
      if (data.request.action === "offer") {
        const settled = Promise.allSettled([offering.get(tab), answer]).finally(() => {
          if (offering.get(tab) === settled) {
            offering.delete(tab);
          }
        });
        offering.set(tab, settled);
      }
      return answer;
    });
    browser.alarms.onAlarm.addListener((alarm) => void expire(alarm.name));
    browser.tabs.onRemoved.addListener((tab) => {
      void forget(tab);
    });
  },
  content() {
    browser.runtime.onMessage.addListener((message: unknown) => {
      const data = message as { kind?: string; item?: string; offer?: ShownOffer } | null;
      if (data?.kind === SHOW_OFFER && data.offer !== undefined) {
        show.save(data.offer);
        return undefined;
      }
      if (data?.kind !== FILL || data.item === undefined) {
        return undefined;
      }
      return fillLogin(data.item);
    });
    void content();
  },
});
