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
  | "daemon.password"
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

const APPROVAL_WAIT_MS = 120_000;
const APPROVAL_POLL_MS = 500;

export type Approved = { ok: unknown } | { error: { code: string; message: string } };

async function waitForApproval(id: string, deadline: number): Promise<Approved> {
  const reply = await call("daemon.approval", { id });
  if (!("ok" in reply)) {
    return { error: { code: "no-answer", message: "Vault did not answer" } };
  }
  const answer = reply.ok as { status?: string; result?: unknown };
  if (answer.status === "approved") {
    return { ok: answer.result ?? {} };
  }
  if (answer.status !== "pending" || Date.now() >= deadline) {
    return { error: { code: "not-approved", message: "Not approved" } };
  }
  await new Promise((done) => setTimeout(done, APPROVAL_POLL_MS));
  return waitForApproval(id, deadline);
}

// 값을 돌려주는 동작은 맥 앱이 Touch ID 창을 띄운다. 확장은 결과가 나올 때까지 기다린다.
export async function callApproved(op: OpId | HostOp, input: unknown): Promise<Approved> {
  let reply: Response;
  try {
    reply = await call(op, input);
  } catch {
    return { error: { code: "no-host", message: "Vault is not installed" } };
  }
  if ("needs-approval" in reply) {
    const id = reply["needs-approval"].id;
    return id === undefined
      ? { error: { code: "not-approved", message: reply["needs-approval"].message } }
      : waitForApproval(id, Date.now() + APPROVAL_WAIT_MS);
  }
  return reply;
}
