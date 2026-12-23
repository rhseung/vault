import type { SiteAccount } from "../../ui/AccountPanel";

export const LOGIN = "vault-login";
export { FILL } from "../../platform/messages";

export type LoginRequest =
  | { action: "accounts" }
  | { action: "fill"; item: string; want: "login" | "code" }
  | { action: "save"; title: string }
  | { action: "offer"; username: string; password: string; newPassword?: string }
  | { action: "never" }
  | { action: "dismiss" }
  | { action: "pending" }
  | { action: "settled" }
  | { action: "recheck" }
  | { action: "unlock" }
  | { action: "last" }
  | { action: "identifier"; username: string }
  | { action: "identifier-get" };

export type Accounts = { host: string; accounts: SiteAccount[] };
export type Filled = {
  user: string;
  password?: string;
  code?: string;
  remaining_seconds?: number;
  period?: number;
  submit?: boolean;
};
export type Offer = {
  host: string;
  url: string;
  username: string;
  password: string;
  newPassword?: string;
  // locked는 금고가 잠겨 있어 새 로그인인지 아직 맞춰 보지 못한 것이다.
  kind: "new" | "update" | "finish" | "locked";
  item?: string;
  title: string;
  settledAt?: number;
};
// 배너로 넘기는 제안. 비밀번호는 백그라운드에만 두고 페이지로 보내지 않는다.
export type ShownOffer = Omit<Offer, "password" | "newPassword">;
// 백그라운드가 맨 위 프레임에 배너를 띄우라고 보내는 메시지.
export const SHOW_OFFER = "vault-login-offer";
export type LastFilled = { item: string; title: string; host: string; at: number };
export type Identifier = { host: string; username: string; at: number };

// 백그라운드가 undefined로 답하면 Chromium은 null로 넘긴다.
export const ask = async <T>(request: LoginRequest): Promise<T | undefined> =>
  ((await browser.runtime.sendMessage({ kind: LOGIN, request })) as T | null) ?? undefined;
