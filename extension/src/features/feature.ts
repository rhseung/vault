import type { ContentScriptContext } from "wxt/utils/content-script-context";

export type Feature = {
  id: string;
  background?: () => void;
  content?: (ctx: ContentScriptContext) => void;
};

export function defineFeature(feature: Feature): Feature {
  return feature;
}
