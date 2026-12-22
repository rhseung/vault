import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { Options } from "../../ui/Options";

const root = document.getElementById("root");
if (root !== null) {
  createRoot(root).render(
    <StrictMode>
      <Options />
    </StrictMode>,
  );
}
