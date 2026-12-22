import { bridge } from "../features/passkeys/bridge";

export default defineContentScript({
  matches: ["<all_urls>"],
  runAt: "document_start",
  exclude: ["safari"],
  main() {
    bridge();
  },
});
