import json
import os
import socket
from pathlib import Path

__all__ = ["VaultError", "resolve", "socket_path", "caller"]

# vault CLI와 같은 목록이다. crates/core의 AGENT_VARS가 바뀌면 같이 바꾼다(cargo test가 확인한다).
AGENT_VARS = (
    ("CLAUDECODE", "claude-code"),
    ("CODEX_SANDBOX", "codex"),
    ("CURSOR_AGENT", "cursor"),
    ("GEMINI_CLI", "gemini"),
)


class VaultError(Exception):
    def __init__(self, code, message, approval_id=None):
        super().__init__(message)
        self.code = code
        self.approval_id = approval_id


def socket_path(env=None):
    env = os.environ if env is None else env
    if env.get("VAULT_SOCKET"):
        return env["VAULT_SOCKET"]
    home = env.get("HOME") or str(Path.home())
    return str(Path(home) / ".vault" / "vaultd.sock")


def caller(env=None):
    env = os.environ if env is None else env
    for var, name in AGENT_VARS:
        if var in env:
            return {"caller": "agent", "name": name}
    return {"caller": "human"}


def _send(path, request):
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as conn:
            conn.connect(path)
            conn.sendall(json.dumps(request).encode() + b"\n")
            buffer = b""
            while b"\n" not in buffer:
                chunk = conn.recv(65536)
                if not chunk:
                    break
                buffer += chunk
    except OSError:
        raise VaultError("unavailable", "vaultd is not running") from None
    try:
        return json.loads(buffer.split(b"\n", 1)[0])
    except ValueError:
        raise VaultError("internal", "vaultd sent a malformed reply") from None


def resolve(reference, socket=None, env=None):
    env = os.environ if env is None else env
    reply = _send(
        socket or socket_path(env),
        {"op": "ref.read", "input": {"ref": reference}, "caller": caller(env)},
    )
    ok = reply.get("ok")
    if isinstance(ok, dict) and isinstance(ok.get("value"), str):
        return ok["value"]
    if "error" in reply:
        raise VaultError(reply["error"].get("code"), reply["error"].get("message", ""))
    if "needs-approval" in reply:
        ask = reply["needs-approval"]
        raise VaultError("needs-approval", ask.get("message", ""), ask.get("id"))
    raise VaultError("internal", "vaultd returned no value")
