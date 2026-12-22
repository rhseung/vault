import { useCallback, useEffect, useState } from "react";

import { FILL } from "../platform/messages";
import { call, callApproved, status, unlock, type Status } from "../platform/native";
import { scanVisibleTab } from "../platform/qr";

import "./fonts.css";
import "./base.css";
import "./fonts.css";
import "./popup.css";
import {
  type PopupField,
  type PopupItem,
  type PopupState,
  type PopupTab,
  PopupView,
} from "./PopupView";

import type { SiteAccount } from "./AccountPanel";
import type { GeneratedPassword } from "./Generated";

const UNLOCK_WAIT_MS = 30_000;

async function activeTab() {
  const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
  return tab;
}

const ok = <T,>(reply: { ok: unknown } | { error: unknown } | object | undefined) =>
  reply !== undefined && "ok" in reply ? (reply.ok as T) : undefined;

async function load(current: Status): Promise<PopupState> {
  if (current !== "ready") {
    return current === "locked" ? { kind: "locked", unlocking: false } : { kind: current };
  }
  const url = (await activeTab())?.url ?? "";
  const [list, texts, site] = await Promise.all([
    call("item.list", {}),
    call("autofill.provider-texts", {}),
    url.startsWith("http") ? call("autofill.site-accounts", { url }) : Promise.resolve(undefined),
  ]);
  const accounts = ok<{ host: string; accounts: SiteAccount[] }>(site);
  const fields = Object.fromEntries(
    (ok<{ items?: { item: string; fields: PopupField[] }[] }>(texts)?.items ?? []).map((t) => [
      t.item,
      t.fields.map(({ id, label }) => ({ id, label })),
    ]),
  );
  return {
    kind: "ready",
    host: accounts?.host ?? "",
    accounts: accounts?.accounts ?? [],
    items: ok<{ items?: PopupItem[] }>(list)?.items ?? [],
    fields,
  };
}

async function waitWhileLocked(current: Status, deadline: number): Promise<Status> {
  if (current !== "locked" || Date.now() >= deadline) {
    return current;
  }
  await new Promise((resolve) => setTimeout(resolve, 1000));
  return waitWhileLocked(await status(), deadline);
}

// 팝업은 화면 QR을 탭 주소와 함께 맥 앱에 넘겨 맞는 로그인에 붙인다. 후보가 여럿이면 새 항목을 만들지 않고 앱에서 고르게 한다.
async function addScannedCode(): Promise<string> {
  const uri = await scanVisibleTab().catch(() => undefined);
  if (uri === undefined || !uri.startsWith("otpauth://")) {
    return "화면에서 2단계 인증 QR을 찾지 못함";
  }
  const website = (await activeTab())?.url;
  const matched = ok<{
    issuer?: string;
    candidates: { id: string; title: string; has_otp: boolean }[];
  }>(await call("item.otp-match", { uri, website }));
  const target = matched?.candidates.length === 1 ? matched.candidates[0] : undefined;
  const set = ok<{ id: string; created: boolean }>(
    await call("item.otp-set", {
      uri,
      website,
      ...(target === undefined ? { title: matched?.issuer } : { id: target.id }),
    }),
  );
  if (set === undefined) {
    return "2단계 인증을 추가하지 못함";
  }
  return `${target?.title ?? matched?.issuer ?? "새 항목"}에 2단계 인증 추가함`;
}

export function Popup() {
  const [state, setState] = useState<PopupState>({ kind: "loading" });
  const [tab, setTab] = useState<PopupTab>("site");
  const [query, setQuery] = useState("");

  const refresh = useCallback(async () => {
    setState(await load(await status()));
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const onUnlock = useCallback(async () => {
    setState({ kind: "locked", unlocking: true });
    setState(await load(await waitWhileLocked(await unlock(), Date.now() + UNLOCK_WAIT_MS)));
  }, []);

  const onLock = useCallback(async () => {
    await call("daemon.lock");
    await refresh();
  }, [refresh]);

  const onFill = useCallback(async (item: string) => {
    const current = await activeTab();
    if (current?.id !== undefined) {
      window.close();
      await browser.tabs.sendMessage(current.id, { kind: FILL, item });
    }
  }, []);

  // 코드는 누를 때 Touch ID를 거쳐 받아 복사하고, 남은 시간 동안만 보여 준다.
  const onCode = useCallback(async () => {
    if (state.kind !== "ready") {
      return;
    }
    const url = (await activeTab())?.url ?? "";
    const account = state.accounts.find((a) => a.code);
    if (account === undefined) {
      return;
    }
    const reply = ok<{ code?: string; remaining_seconds?: number; period?: number }>(
      await callApproved("autofill.site-fill", { url, item: account.item, want: "code" }),
    );
    if (reply?.code === undefined) {
      return;
    }
    await navigator.clipboard.writeText(reply.code);
    setState({
      ...state,
      code: {
        value: reply.code,
        remaining: reply.remaining_seconds ?? 30,
        period: reply.period ?? 30,
      },
      toast: "인증 코드 복사함",
    });
  }, [state]);

  const onGenerate = useCallback(async () => {
    const url = (await activeTab())?.url ?? "";
    const host = url.startsWith("http") ? new URL(url).hostname : undefined;
    const reply = ok<{ passwords: GeneratedPassword[] }>(
      await call("daemon.password", host === undefined ? {} : { host }),
    );
    setState((current) =>
      current.kind === "ready" && reply !== undefined
        ? { ...current, generated: reply.passwords }
        : current,
    );
  }, []);

  const onCopyGenerated = useCallback(async (text: string) => {
    await navigator.clipboard.writeText(text);
    setState((current) =>
      current.kind === "ready" ? { ...current, toast: "비밀번호 복사함" } : current,
    );
  }, []);

  const onCopyField = useCallback(async (item: string, field: PopupField) => {
    const reply = ok<{ text?: string }>(
      await callApproved("autofill.item-copy", { item, field: field.id }),
    );
    const message =
      reply?.text === undefined
        ? `${field.label} 복사하지 못함`
        : await navigator.clipboard.writeText(reply.text).then(() => `${field.label} 복사함`);
    setState((current) => (current.kind === "ready" ? { ...current, toast: message } : current));
  }, []);

  const onScan = useCallback(async () => {
    const message = await addScannedCode();
    setState((current) => (current.kind === "ready" ? { ...current, toast: message } : current));
  }, []);

  return (
    <PopupView
      state={state}
      tab={tab}
      query={query}
      onTab={setTab}
      onQuery={setQuery}
      onUnlock={() => void onUnlock()}
      onLock={() => void onLock()}
      onCopy={(text) =>
        void (state.kind === "ready" && state.generated !== undefined
          ? onCopyGenerated(text)
          : navigator.clipboard.writeText(text))
      }
      onFill={(item) => void onFill(item)}
      onCode={() => void onCode()}
      onScan={() => void onScan()}
      onGenerate={() => void onGenerate()}
      onCloseGenerator={() =>
        setState((current) => {
          if (current.kind !== "ready") {
            return current;
          }
          const { generated: _, ...rest } = current;
          return rest;
        })
      }
      onCopyField={(item, field) => void onCopyField(item, field)}
    />
  );
}
