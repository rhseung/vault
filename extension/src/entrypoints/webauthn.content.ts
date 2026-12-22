import { install } from "../features/passkeys/page";

// 페이지 스크립트보다 먼저 navigator.credentials를 바꿔야 해서 MAIN world에서 문서 시작 때 돈다.
// Firefox는 128부터 MV2에서도 MAIN world를 받는다. <script>로 넣으면 비동기로 붙어 페이지가 먼저 부를 수 있다.
// Safari는 자격 증명 제공자 확장이 패스키를 맡는다.
export default defineContentScript({
  matches: ["<all_urls>"],
  world: "MAIN",
  runAt: "document_start",
  exclude: ["safari"],
  main() {
    install();
  },
});
