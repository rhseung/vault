import json
import os
import socket
import tempfile
import threading
import unittest

from vault_sdk import VaultError, caller, resolve, socket_path


def daemon(reply):
    path = os.path.join(tempfile.mkdtemp(prefix="vault-sdk-"), "d.sock")
    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    server.bind(path)
    server.listen(1)
    seen = {}

    def serve():
        conn, _ = server.accept()
        with conn:
            buffer = b""
            while b"\n" not in buffer:
                buffer += conn.recv(65536)
            seen["request"] = json.loads(buffer)
            conn.sendall(json.dumps(reply).encode() + b"\n")
        server.close()

    threading.Thread(target=serve, daemon=True).start()
    return path, seen


class ResolveTest(unittest.TestCase):
    def test_resolves_through_vaultd(self):
        path, seen = daemon({"ok": {"value": "fake-value"}})
        self.assertEqual(resolve("vault://dev/db/password", socket=path, env={}), "fake-value")
        self.assertEqual(
            seen["request"],
            {"op": "ref.read", "input": {"ref": "vault://dev/db/password"}, "caller": {"caller": "human"}},
        )

    def test_errors(self):
        path, _ = daemon({"error": {"code": "locked", "message": "Vault is locked"}})
        with self.assertRaises(VaultError) as raised:
            resolve("vault://a/b/c", socket=path, env={})
        self.assertEqual(raised.exception.code, "locked")

        path, _ = daemon({"needs-approval": {"op": "ref.read", "message": "approve", "id": "ab12"}})
        with self.assertRaises(VaultError) as raised:
            resolve("vault://a/b/c", socket=path, env={})
        self.assertEqual((raised.exception.code, raised.exception.approval_id), ("needs-approval", "ab12"))

        with self.assertRaises(VaultError) as raised:
            resolve("vault://a/b/c", socket="/nonexistent/vault.sock", env={})
        self.assertEqual(raised.exception.code, "unavailable")

    def test_environment(self):
        self.assertEqual(socket_path({"HOME": "/Users/me"}), "/Users/me/.vault/vaultd.sock")
        self.assertEqual(socket_path({"VAULT_SOCKET": "/tmp/v.sock"}), "/tmp/v.sock")
        self.assertEqual(caller({"CLAUDECODE": "1"}), {"caller": "agent", "name": "claude-code"})


if __name__ == "__main__":
    unittest.main()
