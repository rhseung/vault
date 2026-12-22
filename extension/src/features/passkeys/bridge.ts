import { confirmCreate, pick } from "./picker";
import { BRIDGE, PAGE, type Reply, type Request, RUNTIME } from "./wire";

async function forward(request: Request, confirmed = false): Promise<Reply> {
  if (request.action === "create" && !confirmed) {
    const { user, rp } = request.options;
    const title = rp.name === "" ? (rp.id ?? window.location.hostname) : rp.name;
    if (!(await confirmCreate(user.name, title))) {
      return { fallback: true };
    }
  }
  const reply = (await browser.runtime.sendMessage({ kind: RUNTIME, request })) as
    | Reply
    | undefined;
  if (reply === undefined) {
    return { fallback: true };
  }
  if ("choices" in reply && request.action === "get") {
    const chosen = await pick(reply.choices);
    if (chosen === undefined) {
      return { error: { name: "NotAllowedError", message: "The person closed the passkey list" } };
    }
    return forward({ action: "get", options: { ...request.options, credential: chosen } });
  }
  return reply;
}

export function bridge() {
  window.addEventListener("message", (event: MessageEvent) => {
    const data = event.data as { source?: string; id?: string; request?: Request } | null;
    if (event.source !== window || data?.source !== PAGE || data.request === undefined) {
      return;
    }
    const { id, request } = data;
    void forward(request)
      .catch((): Reply => ({ fallback: true }))
      .then((reply) => window.postMessage({ source: BRIDGE, id, reply }, window.location.origin));
  });
}
