import { call, type Response } from "../../platform/native";
import { defineFeature } from "../feature";

import { domError, type Reply, type Request, RUNTIME } from "./wire";

const APPROVAL_WAIT_MS = 120_000;
const POLL_MS = 500;

const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

async function approved(id: string, deadline: number): Promise<Reply> {
  const reply = await call("daemon.approval", { id });
  if (!("ok" in reply)) {
    return { error: { name: "NotAllowedError", message: "Vault did not answer" } };
  }
  const answer = reply.ok as { status?: string; result?: Record<string, unknown> };
  if (answer.status === "approved") {
    return outcome({ ok: answer.result ?? {} });
  }
  if (answer.status !== "pending" || Date.now() >= deadline) {
    return { error: { name: "NotAllowedError", message: "The passkey was not approved" } };
  }
  await sleep(POLL_MS);
  return approved(id, deadline);
}

function outcome(reply: Response): Reply | Promise<Reply> {
  if ("needs-approval" in reply) {
    const id = reply["needs-approval"].id;
    return id === undefined
      ? { error: { name: "NotAllowedError", message: reply["needs-approval"].message } }
      : approved(id, Date.now() + APPROVAL_WAIT_MS);
  }
  if ("error" in reply) {
    // 데몬이 없거나 잠겨 있거나 이 사이트의 패스키가 없으면 브라우저가 원래대로 처리하게 한다.
    if (
      ["locked", "unknown-op"].includes(reply.error.code) ||
      reply.error.message.startsWith("NotAllowedError: no passkey")
    ) {
      return { fallback: true };
    }
    return { error: domError(reply.error.message) };
  }
  const ok = reply.ok as { credential?: unknown; choices?: unknown; error?: string };
  if (typeof ok.error === "string") {
    return { error: domError(ok.error) };
  }
  if (Array.isArray(ok.choices)) {
    return { choices: ok.choices as Extract<Reply, { choices: unknown }>["choices"] };
  }
  if (ok.credential !== undefined) {
    return { credential: ok.credential as Extract<Reply, { credential: unknown }>["credential"] };
  }
  return { fallback: true };
}

// 출처는 페이지가 보낸 값을 믿지 않고 브라우저가 알려 준 보낸 쪽 주소에서 읽는다.
export async function handle(request: Request, url: string | undefined): Promise<Reply> {
  if (url === undefined) {
    return { fallback: true };
  }
  const origin = new URL(url).origin;
  try {
    const reply =
      request.action === "create"
        ? await call("autofill.passkey-create", { origin, ...request.options })
        : await call("autofill.passkey-get", { origin, ...request.options });
    return await outcome(reply);
  } catch {
    return { fallback: true };
  }
}

export const feature = defineFeature({
  id: "passkeys",
  background() {
    browser.runtime.onMessage.addListener((message: unknown, sender) => {
      const data = message as { kind?: string; request?: Request } | null;
      if (data?.kind !== RUNTIME || data.request === undefined || sender.tab === undefined) {
        return undefined;
      }
      return handle(data.request, sender.url);
    });
  },
});
