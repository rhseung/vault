import { features } from "../features";

export default defineContentScript({
  matches: ["<all_urls>"],
  runAt: "document_idle",
  main(ctx) {
    for (const feature of features) {
      feature.content?.(ctx);
    }
  },
});
