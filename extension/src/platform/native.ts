import identity from "../../identity.json" with { type: "json" };

import type { OpId } from "../generated/registry";

export const NATIVE_HOST = identity.host;

type HostOp =
  | "host.ping"
  | "daemon.status"
  | "daemon.unlock"
  | "daemon.lock"
  | "daemon.fill-candidates"
  | "daemon.fill"
  | "daemon.approval";

export type Response =
  | { ok: unknown }
  | { error: { code: string; message: string } }
  | { "needs-approval": { op: string; message: string; id?: string } };

export async function call(op: OpId | HostOp, input: unknown = {}): Promise<Response> {
  return (await browser.runtime.sendNativeMessage(NATIVE_HOST, { op, input })) as Response;
}

export type Status = "no-host" | "app-off" | "locked" | "ready";

// sendNativeMessage는 호스트가 등록되지 않았거나 실행할 수 없을 때 예외를 던진다.
export async function status(): Promise<Status> {
  let reply: Response;
  try {
    reply = await call("daemon.status");
  } catch {
    return "no-host";
  }
  if ("ok" in reply) {
    return (reply.ok as { locked?: boolean }).locked === false ? "ready" : "locked";
  }
  return "app-off";
}

export async function unlock(): Promise<Status> {
  try {
    await call("daemon.unlock");
  } catch {
    return "no-host";
  }
  return status();
}
