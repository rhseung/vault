import { createRoot } from "react-dom/client";

import styles from "../../ui/base.css?inline";
import { type PasskeyChoice, PasskeyPicker } from "../../ui/PasskeyPicker";

// 페이지 CSS가 섞이지 않게 닫힌 shadow root에 그린다. 글꼴 파일은 페이지 출처로 요청되므로 시스템 글꼴을 쓴다.
export function pick(choices: PasskeyChoice[]): Promise<string | undefined> {
  return new Promise((done) => {
    const host = document.createElement("vault-passkey-picker");
    host.style.cssText = "all:initial;position:fixed;top:16px;right:16px;z-index:2147483647";
    const shadow = host.attachShadow({ mode: "closed" });
    const style = document.createElement("style");
    style.textContent = styles;
    const mount = document.createElement("div");
    shadow.append(style, mount);
    document.documentElement.append(host);
    const root = createRoot(mount);
    const finish = (credential: string | undefined) => {
      root.unmount();
      host.remove();
      done(credential);
    };
    root.render(
      <PasskeyPicker
        site={window.location.hostname}
        choices={choices}
        onPick={(credential) => finish(credential)}
        onClose={() => finish(undefined)}
      />,
    );
  });
}
