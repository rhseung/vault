import { defineConfig } from "wxt";

import identity from "./identity.json" with { type: "json" };

export default defineConfig({
  srcDir: "src",
  modules: ["@wxt-dev/module-react"],
  manifest: ({ browser }) => ({
    name: "Vault",
    permissions: ["nativeMessaging", "storage", "activeTab"],
    // 네이티브 호스트 매니페스트가 이 id만 허용한다. 압축 해제 설치에서도 id가 바뀌지 않게 공개 키를 고정한다.
    ...(browser === "firefox" || browser === "safari" ? {} : { key: identity.key }),
    ...(browser === "firefox"
      ? {
          browser_specific_settings: {
            gecko: { id: identity.gecko_id, strict_min_version: "128.0" },
          },
          web_accessible_resources: ["webauthn-page.js"],
        }
      : {}),
  }),
});
