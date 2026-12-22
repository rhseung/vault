import { serve } from "../../platform/bridge";
import { defineFeature } from "../feature";

export const feature = defineFeature({
  id: "bridge",
  background() {
    serve();
  },
});
