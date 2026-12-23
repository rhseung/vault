import { createRoot } from "react-dom/client";

import styles from "./base.css?inline";

import type { ReactNode } from "react";

export type Mounted = {
  render: (node: ReactNode) => void;
  close: () => void;
  isOpen: () => boolean;
};

// 페이지 CSS가 섞이지 않게 닫힌 shadow root에 그리고 오른쪽 위에 띄운다. 패널은 한 번에 하나만 둔다.
let current: Mounted | undefined;

export function mountPanel(onClose?: () => void): Mounted {
  current?.close();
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
  const mounted: Mounted = {
    render: (node) => root.render(node),
    close: () => {
      root.unmount();
      host.remove();
      onClose?.();
      if (current === mounted) {
        current = undefined;
      }
    },
    isOpen: () => current === mounted,
  };
  current = mounted;
  return mounted;
}
