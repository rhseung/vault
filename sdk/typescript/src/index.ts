import { connect } from "node:net";
import { homedir } from "node:os";
import { join } from "node:path";

// vault CLI와 같은 목록이다. crates/core의 AGENT_VARS가 바뀌면 같이 바꾼다(cargo test가 확인한다).
const AGENT_VARS: ReadonlyArray<readonly [string, string]> = [
  ["CLAUDECODE", "claude-code"],
  ["CODEX_SANDBOX", "codex"],
  ["CURSOR_AGENT", "cursor"],
  ["GEMINI_CLI", "gemini"],
];

export type ErrorCode =
  | "unknown-op"
  | "input"
  | "not-found"
  | "denied"
  | "locked"
  | "internal"
  | "needs-approval"
  | "unavailable";

export class VaultError extends Error {
  readonly code: ErrorCode;
  readonly approvalId: string | undefined;

  constructor(code: ErrorCode, message: string, approvalId?: string) {
    super(message);
    this.name = "VaultError";
    this.code = code;
    this.approvalId = approvalId;
  }
}

export type Options = {
  socket?: string;
  env?: Record<string, string | undefined>;
};

type Reply = {
  ok?: { value?: unknown };
  error?: { code: ErrorCode; message: string };
  "needs-approval"?: { message: string; id?: string };
};

type Caller = { caller: "human" } | { caller: "agent"; name: string };

export function socketPath(env: Record<string, string | undefined> = process.env): string {
  return env["VAULT_SOCKET"] || join(env["HOME"] || homedir(), ".vault", "vaultd.sock");
}

export function caller(env: Record<string, string | undefined> = process.env): Caller {
  const found = AGENT_VARS.find(([name]) => env[name] !== undefined);
  return found ? { caller: "agent", name: found[1] } : { caller: "human" };
}

function send(path: string, request: unknown): Promise<Reply> {
  return new Promise((done, reject) => {
    const socket = connect(path);
    let buffer = "";
    socket.setEncoding("utf8");
    socket.on("connect", () => socket.write(`${JSON.stringify(request)}\n`));
    socket.on("data", (chunk: string) => {
      buffer += chunk;
      const end = buffer.indexOf("\n");
      if (end >= 0) {
        socket.end();
        try {
          done(JSON.parse(buffer.slice(0, end)) as Reply);
        } catch {
          reject(new VaultError("internal", "vaultd sent a malformed reply"));
        }
      }
    });
    socket.on("error", () => reject(new VaultError("unavailable", "vaultd is not running")));
  });
}

export async function resolve(reference: string, options: Options = {}): Promise<string> {
  const env = options.env ?? process.env;
  const reply = await send(options.socket ?? socketPath(env), {
    op: "ref.read",
    input: { ref: reference },
    caller: caller(env),
  });
  if (typeof reply.ok?.value === "string") {
    return reply.ok.value;
  }
  if (reply.error) {
    throw new VaultError(reply.error.code, reply.error.message);
  }
  const ask = reply["needs-approval"];
  if (ask) {
    throw new VaultError("needs-approval", ask.message, ask.id);
  }
  throw new VaultError("internal", "vaultd returned no value");
}
