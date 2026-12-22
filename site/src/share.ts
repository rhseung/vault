import { xchacha20poly1305 } from "@noble/ciphers/chacha.js";

import "../../extension/src/ui/fonts.css";
import "../../extension/src/ui/base.css";

import "./share.css";

const CONTAINER = "iCloud.me.rhseung.vault";
const LINK_INFO = "vault/v1/link";
const NONCE_LEN = 24;
const MASK = "••••••••••";

type SharedField = {
  label: string;
  lines: string[];
  concealed: boolean;
};

type Shared = {
  v: number;
  type: string;
  title: string;
  expires_ms: number;
  fields: SharedField[];
};

class Problem extends Error {}

const app = document.querySelector<HTMLElement>("#app");

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function bytes(base64: string, url = false): Uint8Array {
  let text = base64;
  if (url) text = text.replaceAll("-", "+").replaceAll("_", "/");
  text = text.padEnd(Math.ceil(text.length / 4) * 4, "=");
  return Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
}

function aad(id: string): Uint8Array {
  const encoder = new TextEncoder();
  const info = encoder.encode(LINK_INFO);
  const name = encoder.encode(id);
  const out = new Uint8Array(info.length + 1 + name.length);
  out.set(info, 0);
  out.set(name, info.length + 1);
  return out;
}

// 링크 형식과 암호문 배치는 vault-core crypto/link.rs와 같아야 한다.
function open(id: string, key: Uint8Array, sealed: Uint8Array): Shared {
  if (sealed[0] !== 1 || sealed.length < 1 + NONCE_LEN + 16) throw new Problem("열 수 없는 링크");
  const nonce = sealed.subarray(1, 1 + NONCE_LEN);
  const body = sealed.subarray(1 + NONCE_LEN);
  let plain: Uint8Array;
  try {
    plain = xchacha20poly1305(key, nonce, aad(id)).decrypt(body);
  } catch {
    throw new Problem("열 수 없는 링크");
  }
  return JSON.parse(new TextDecoder().decode(plain)) as Shared;
}

async function fetchSealed(id: string): Promise<Uint8Array> {
  const token = import.meta.env.VITE_CLOUDKIT_API_TOKEN as string | undefined;
  if (!token) throw new Problem("열 수 없는 링크");
  const url = `https://api.apple-cloudkit.com/database/1/${CONTAINER}/production/public/records/lookup?ckAPIToken=${encodeURIComponent(token)}`;
  const response = await fetch(url, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ records: [{ recordName: id }], desiredKeys: ["sealed"] }),
  });
  if (!response.ok) throw new Problem("링크를 불러오지 못함");
  const result = (await response.json()) as {
    records?: { serverErrorCode?: string; fields?: { sealed?: { value?: string } } }[];
  };
  const value = result.records?.[0]?.fields?.sealed?.value;
  if (!value) throw new Problem("만료된 링크");
  return bytes(value);
}

async function copy(text: string, row: HTMLElement, label: HTMLElement, name: string) {
  await navigator.clipboard.writeText(text);
  row.dataset.copied = "true";
  label.textContent = "복사함";
  setTimeout(() => {
    delete row.dataset.copied;
    label.textContent = name;
  }, 1200);
}

function fieldRow(field: SharedField): HTMLElement {
  const row = el("button", "share-row");
  row.type = "button";
  const label = el("span", "share-label", field.label);
  const value = el("span", "share-value");
  const text = field.lines.join("\n");
  let shown = !field.concealed;
  const paint = () => {
    value.textContent = shown ? text : MASK;
    value.classList.toggle("share-masked", !shown);
  };
  paint();
  row.append(label, value);
  row.addEventListener("click", () => void copy(text, row, label, field.label));
  if (!field.concealed) return row;
  const wrap = el("div", "share-concealed");
  const toggle = el("button", "share-toggle", "보기");
  toggle.type = "button";
  toggle.addEventListener("click", () => {
    shown = !shown;
    toggle.textContent = shown ? "가리기" : "보기";
    paint();
  });
  wrap.append(row, toggle);
  return wrap;
}

function render(shared: Shared) {
  if (!app) return;
  const title = el("h1", "share-title", shared.title || "제목 없음");
  const card = el("div", "card share-card");
  for (const field of shared.fields) card.append(fieldRow(field));
  const until = new Intl.DateTimeFormat("ko-KR", {
    month: "long",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(shared.expires_ms));
  const expiry = el("p", "share-expiry", `${until}까지`);
  app.replaceChildren(title, card, expiry);
}

function fail(message: string) {
  app?.replaceChildren(el("p", "share-problem", message));
}

async function main() {
  const fragment = location.hash.slice(1);
  const dot = fragment.indexOf(".");
  if (dot <= 0) return fail("열 수 없는 링크");
  const id = fragment.slice(0, dot);
  const key = bytes(fragment.slice(dot + 1), true);
  if (key.length !== 32) return fail("열 수 없는 링크");
  try {
    const shared = open(id, key, await fetchSealed(id));
    if (shared.expires_ms <= Date.now()) return fail("만료된 링크");
    render(shared);
  } catch (error) {
    fail(error instanceof Problem ? error.message : "링크를 불러오지 못함");
  }
}

void main();
