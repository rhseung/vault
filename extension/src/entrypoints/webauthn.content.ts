import { install } from "../features/passkeys/page";

// 페이지 스크립트보다 먼저 navigator.credentials를 바꿔야 해서 MAIN world에서 문서 시작 때 돈다.
// Firefox MV2는 MAIN world가 없어 passkeys 콘텐츠 스크립트가 webauthn-page를 넣는다.
// Safari는 자격 증명 제공자 확장이 패스키를 맡는다.
export default defineContentScript({
  matches: ["<all_urls>"],
  world: "MAIN",
  runAt: "document_start",
  exclude: ["firefox", "safari"],
  main() {
    install();
  },
});
