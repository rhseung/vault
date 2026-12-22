import { features } from "../features";

export default defineContentScript({
  matches: ["<all_urls>"],
  runAt: "document_idle",
  // 로그인 폼을 iframe에 두는 사이트(결제, 통합 로그인)가 있어 모든 프레임에 넣는다.
  allFrames: true,
  main(ctx) {
    for (const feature of features) {
      feature.content?.(ctx);
    }
  },
});
