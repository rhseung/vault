import { useCallback, useEffect, useState } from "react";

import { call, status, unlock, type Status } from "../platform/native";

import "./fonts.css";
import "./base.css";
import "./fonts.css";
import "./popup.css";
import { type PopupItem, type PopupState, PopupView } from "./PopupView";

const UNLOCK_WAIT_MS = 30_000;

async function load(current: Status): Promise<PopupState> {
  if (current !== "ready") {
    return current === "locked" ? { kind: "locked", unlocking: false } : { kind: current };
  }
  const reply = await call("item.list", {});
  const items = "ok" in reply ? ((reply.ok as { items?: PopupItem[] }).items ?? []) : [];
  return { kind: "ready", items };
}

async function waitWhileLocked(current: Status, deadline: number): Promise<Status> {
  if (current !== "locked" || Date.now() >= deadline) {
    return current;
  }
  await new Promise((resolve) => setTimeout(resolve, 1000));
  return waitWhileLocked(await status(), deadline);
}

export function Popup() {
  const [state, setState] = useState<PopupState>({ kind: "loading" });

  const refresh = useCallback(async () => {
    setState(await load(await status()));
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // 잠금 해제는 맥 앱이 Touch ID를 띄워 처리하므로 팝업은 풀릴 때까지 상태만 다시 본다.
  const onUnlock = useCallback(async () => {
    setState({ kind: "locked", unlocking: true });
    setState(await load(await waitWhileLocked(await unlock(), Date.now() + UNLOCK_WAIT_MS)));
  }, []);

  const onLock = useCallback(async () => {
    await call("daemon.lock");
    await refresh();
  }, [refresh]);

  const onCopy = useCallback((text: string) => {
    void navigator.clipboard.writeText(text);
  }, []);

  return (
    <PopupView
      state={state}
      onUnlock={() => void onUnlock()}
      onLock={() => void onLock()}
      onCopy={onCopy}
    />
  );
}
