import { createRoot } from "react-dom/client";

import styles from "./base.css?inline";

import type { ReactNode } from "react";

export type Mounted = {
  render: (node: ReactNode) => void;
  close: () => void;
  isOpen: () => boolean;
};

// 페이지 CSS가 섞이지 않게 닫힌 shadow root에 그리고 오른쪽 위에 띄운다. 패널은 한 번에 하나만 둔다.
// 패스키 콘텐츠 스크립트는 따로 묶여 모듈 변수가 나뉜다. 같은 격리된 세계의 전역에 두어 서로의 패널을 안다. 페이지는 볼 수 없다.
type Slot = {
  current?: (Mounted & { exclusive: boolean }) | undefined;
  queued?: (() => void) | undefined;
};
const holder = globalThis as { vaultPanel?: Slot };
const slot: Slot = (holder.vaultPanel ??= {});

export const exclusiveOpen = () => slot.current?.exclusive === true;

// 답을 기다리는 페이지가 있는 패널(패스키)은 덮지 않고, 닫힌 뒤에 띄운다.
export function whenFree(run: () => void) {
  if (exclusiveOpen()) {
    slot.queued = run;
  } else {
    run();
  }
}

export function mountPanel(onClose?: () => void, exclusive = false): Mounted {
  slot.current?.close();
  const host = document.createElement("vault-panel");
  host.style.cssText = "all:initial;position:fixed;top:12px;right:12px;z-index:2147483647";
  const shadow = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = styles;
  const mount = document.createElement("div");
  shadow.append(style, mount);
  // 페이지에는 키 이벤트의 target이 이 host로 보여 "입력란이면 무시"하는 한 글자 단축키가 패널 입력을 가로챈다.
  for (const type of ["keydown", "keypress", "keyup"]) {
    host.addEventListener(type, (event) => event.stopPropagation());
  }
  document.documentElement.append(host);
  const root = createRoot(mount);
  let closed = false;
  const mounted = {
    exclusive,
    render: (node: ReactNode) => root.render(node),
    close: () => {
      if (closed) {
        return;
      }
      closed = true;
      root.unmount();
      host.remove();
      onClose?.();
      if (slot.current === mounted) {
        slot.current = undefined;
      }
      if (exclusive && slot.queued !== undefined) {
        const run = slot.queued;
        slot.queued = undefined;
        queueMicrotask(() => whenFree(run));
      }
    },
    isOpen: () => slot.current === mounted,
  };
  slot.current = mounted;
  return mounted;
}
