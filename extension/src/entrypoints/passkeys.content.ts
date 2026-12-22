import { injectScript } from "wxt/utils/inject-script";

import { bridge } from "../features/passkeys/bridge";

export default defineContentScript({
  matches: ["<all_urls>"],
  runAt: "document_start",
  exclude: ["safari"],
  main() {
    bridge();
    if (import.meta.env.FIREFOX) {
      void injectScript("/webauthn-page.js");
    }
  },
});
