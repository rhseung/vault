import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { createServer, type Server } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";

import { caller, resolve, socketPath, type VaultError } from "../src/index.ts";

const servers: Server[] = [];
after(() => servers.forEach((s) => s.close()));

type Request = { op: string; input: unknown; caller: unknown };

function daemon(reply: (request: Request) => unknown): Promise<string> {
  const path = join(mkdtempSync(join(tmpdir(), "vault-sdk-")), "d.sock");
  const server = createServer((socket) => {
    let buffer = "";
    socket.setEncoding("utf8");
    socket.on("data", (chunk: string) => {
      buffer += chunk;
      if (buffer.includes("\n")) {
        socket.end(`${JSON.stringify(reply(JSON.parse(buffer) as Request))}\n`);
      }
    });
  });
  servers.push(server);
  return new Promise((done) => server.listen(path, () => done(path)));
}

test("resolves a reference through vaultd", async () => {
  const socket = await daemon((request) => {
    assert.equal(request.op, "ref.read");
    assert.deepEqual(request.input, { ref: "vault://dev/db/password" });
    assert.deepEqual(request.caller, { caller: "human" });
    return { ok: { value: "fake-value" } };
  });
  assert.equal(await resolve("vault://dev/db/password", { socket, env: {} }), "fake-value");
});

test("reports locked, approval and missing daemon", async () => {
  const locked = await daemon(() => ({ error: { code: "locked", message: "Vault is locked" } }));
  await assert.rejects(
    resolve("vault://a/b/c", { socket: locked, env: {} }),
    (e: VaultError) => e.code === "locked",
  );
  const ask = await daemon(() => ({
    "needs-approval": { op: "ref.read", message: "approve", id: "ab12" },
  }));
  await assert.rejects(
    resolve("vault://a/b/c", { socket: ask, env: {} }),
    (e: VaultError) => e.code === "needs-approval" && e.approvalId === "ab12",
  );
  await assert.rejects(
    resolve("vault://a/b/c", { socket: "/nonexistent/vault.sock", env: {} }),
    (e: VaultError) => e.code === "unavailable",
  );
});

test("finds the socket and the caller from the environment", () => {
  assert.equal(socketPath({ HOME: "/Users/me" }), "/Users/me/.vault/vaultd.sock");
  assert.equal(socketPath({ VAULT_SOCKET: "/tmp/v.sock" }), "/tmp/v.sock");
  assert.deepEqual(caller({ CLAUDECODE: "1" }), { caller: "agent", name: "claude-code" });
});
