import { defineConfig } from "wxt";

import identity from "./identity.json" with { type: "json" };

export default defineConfig({
  srcDir: "src",
  modules: ["@wxt-dev/module-react"],
  manifest: ({ browser }) => ({
    name: "Vault",
    permissions: ["nativeMessaging", "storage", "activeTab", "alarms"],
    // 네이티브 호스트 매니페스트가 이 id만 허용한다. 압축 해제 설치에서도 id가 바뀌지 않게 공개 키를 고정한다.
    ...(browser === "firefox" || browser === "safari" ? {} : { key: identity.key }),
    ...(browser === "firefox"
      ? {
          browser_specific_settings: {
            gecko: {
              id: identity.gecko_id,
              strict_min_version: "140.0",
              // 값은 이 기기의 Vault 앱으로만 가고 확장이 밖으로 보내는 데이터는 없다.
              data_collection_permissions: { required: ["none"] },
            },
            gecko_android: { strict_min_version: "142.0" },
          },
        }
      : {}),
  }),
});
