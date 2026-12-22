// 페이지(MAIN world)와 콘텐츠 스크립트 사이의 메시지. 바이트는 모두 base64url 문자열로 옮긴다.
import type { PasskeyChoice as Choice } from "../../ui/PasskeyPicker";

export const PAGE = "vault-passkey-page";
export const BRIDGE = "vault-passkey-bridge";
export const RUNTIME = "vault-passkey";

export type CreateOptions = {
  rp: { id?: string; name: string };
  user: { id: string; name: string; display_name: string };
  challenge: string;
  algorithms: number[];
  exclude: string[];
};

export type GetOptions = {
  rp_id?: string;
  challenge: string;
  allow: string[];
  credential?: string;
};

export type { Choice };

export type Request =
  | { action: "create"; options: CreateOptions }
  | { action: "get"; options: GetOptions };

export type Reply =
  | { credential: CredentialJSON }
  | { choices: Choice[] }
  | { fallback: true }
  | { error: { name: string; message: string } };

export type CredentialJSON = {
  id: string;
  rawId: string;
  type: "public-key";
  authenticatorAttachment: string;
  response: Record<string, unknown>;
  clientExtensionResults: Record<string, unknown>;
};

export function toBase64Url(bytes: BufferSource): string {
  const view =
    bytes instanceof ArrayBuffer
      ? new Uint8Array(bytes)
      : new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let binary = "";
  for (const byte of view) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

export function fromBase64Url(text: string): ArrayBuffer {
  const padded = text
    .replaceAll("-", "+")
    .replaceAll("_", "/")
    .padEnd(Math.ceil(text.length / 4) * 4, "=");
  const binary = atob(padded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    out[i] = binary.charCodeAt(i);
  }
  return out.buffer;
}

// 데몬 오류 문구는 "NotAllowedError: ..."처럼 DOMException 이름으로 시작한다.
export function domError(message: string): { name: string; message: string } {
  const match = /^(\w+Error): (.*)$/.exec(message);
  return match
    ? { name: match[1] ?? "NotAllowedError", message: match[2] ?? "" }
    : { name: "NotAllowedError", message };
}
