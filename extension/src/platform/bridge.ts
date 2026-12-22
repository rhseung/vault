import { call, callApproved, type Response } from "./native";

export type PageOption = { value: string; text: string };

export type PageField = {
  autocomplete?: string;
  type?: string;
  name?: string;
  id?: string;
  label?: string;
  aria_label?: string;
  placeholder?: string;
  maxlength?: number;
  class?: string;
  readonly?: boolean;
  options?: PageOption[];
};

export type Ask =
  | { kind: "candidates"; fields: PageField[] }
  | {
      kind: "fill";
      item: string;
      fields: PageField[];
      only?: number[];
      chosen?: { index: number; field: string };
    }
  | { kind: "code"; fields: PageField[]; index: number }
  | { kind: "learn"; signature: string; item: string; field: string }
  | { kind: "ignore"; signature: string }
  | { kind: "unlock" }
  | { kind: "passwords"; rules?: string };

export type Reply = Response | { error: { code: string; message: string } };

const CODE_WINDOW_MS = 5 * 60 * 1000;

export async function ask(message: Ask): Promise<Reply> {
  return (await browser.runtime.sendMessage({ vault: message })) as Reply;
}

function host(url: string): string {
  try {
    return new URL(url).hostname;
  } catch {
    return "";
  }
}

async function relay(op: Parameters<typeof call>[0], input: unknown): Promise<Reply> {
  try {
    return await call(op, input);
  } catch {
    return { error: { code: "no-host", message: "Vault is not connected" } };
  }
}

// 카드나 신분 정보, 다시 확인할 칸은 맥 앱 확인을 거친 뒤에 값이 온다.
async function relayFill(input: unknown): Promise<Reply> {
  const reply = await callApproved("daemon.fill", input);
  if ("ok" in reply) {
    const failed = (reply.ok as { error?: string } | undefined)?.error;
    return failed === undefined ? reply : { error: { code: "not-filled", message: failed } };
  }
  return reply;
}

// 로그인한 탭에서 곧 코드 칸이 나오면 같은 항목의 일회용 코드를 넣는다.
const lastLogin = new Map<number, { item: string; at: number }>();
// 코드 칸은 포커스마다 요청이 오므로, 승인을 기다리는 요청이 있으면 그것을 같이 기다린다.
const codeRequests = new Map<string, Promise<Reply>>();

// 페이지 주소는 메시지 내용이 아니라 브라우저가 알려 준 보낸 쪽 주소를 쓴다. 다른 사이트 항목을 꺼내 가지 못하게 한다.
export function serve() {
  browser.tabs.onRemoved.addListener((tab) => lastLogin.delete(tab));
  browser.runtime.onMessage.addListener((message: unknown, sender) => {
    const request = (message as { vault?: Ask } | undefined)?.vault;
    const page = sender.url;
    if (request === undefined || page === undefined || sender.id !== browser.runtime.id) {
      return undefined;
    }
    return answer(request, page, sender.tab?.id);
  });
}

async function answer(message: Ask, page: string, tab: number | undefined): Promise<Reply> {
  switch (message.kind) {
    case "candidates":
      return relay("daemon.fill-candidates", { page, fields: message.fields });
    case "fill": {
      const reply = await relayFill({
        page,
        item: message.item,
        fields: message.fields,
        ...(message.only === undefined ? {} : { only: message.only }),
        ...(message.chosen === undefined ? {} : { chosen: message.chosen }),
      });
      if (tab !== undefined && "ok" in reply) {
        lastLogin.set(tab, { item: message.item, at: Date.now() });
      }
      return reply;
    }
    case "code": {
      const login = tab === undefined ? undefined : lastLogin.get(tab);
      if (login === undefined || Date.now() - login.at > CODE_WINDOW_MS) {
        return { error: { code: "no-login", message: "no recent login in this tab" } };
      }
      // 같은 탭이라도 다른 사이트나 프레임이면 새로 물어 데몬이 그 주소로 사이트를 확인하게 한다.
      const key = JSON.stringify([tab, page, login.item, message.index]);
      const pending = codeRequests.get(key);
      if (pending !== undefined) {
        return pending;
      }
      const request = relayFill({
        page,
        item: login.item,
        fields: message.fields,
        only: [message.index],
      }).then((reply) => {
        // 거절하거나 넣을 코드가 없으면 이 로그인으로 다시 묻지 않는다.
        if (tab !== undefined && !("ok" in reply)) {
          lastLogin.delete(tab);
        }
        return reply;
      });
      codeRequests.set(key, request);
      void request.finally(() => codeRequests.delete(key));
      return request;
    }
    case "learn":
      return relay("autofill.learn", {
        host: host(page),
        signature: message.signature,
        fill: "field",
        item: message.item,
        field: message.field,
      });
    case "ignore":
      return relay("autofill.ignore", { host: host(page), signature: message.signature });
    case "unlock":
      return relay("daemon.unlock", {});
    case "passwords":
      return relay("daemon.password", {
        host: host(page),
        ...(message.rules === undefined ? {} : { rules: message.rules }),
      });
  }
}
