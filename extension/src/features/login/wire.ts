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
  kind: "new" | "update" | "finish";
  item?: string;
  title: string;
};
// 배너로 넘기는 제안. 비밀번호는 백그라운드에만 두고 페이지로 보내지 않는다.
export type ShownOffer = Omit<Offer, "password">;
export type LastFilled = { item: string; title: string; host: string; at: number };
export type Identifier = { host: string; username: string; at: number };

export const ask = <T>(request: LoginRequest) =>
  browser.runtime.sendMessage({ kind: LOGIN, request }) as Promise<T | undefined>;
