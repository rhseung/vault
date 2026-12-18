import { features } from "../features";

export default defineBackground(() => {
  for (const feature of features) {
    feature.background?.();
  }
});
