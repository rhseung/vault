import { FILL_KINDS, type FillKind } from "../../generated/registry";
import { defineFeature } from "../feature";

const kinds = new Set<string>(FILL_KINDS);

export function fillKind(input: HTMLInputElement): FillKind | undefined {
  const token = input.autocomplete.trim().split(/\s+/).at(-1)?.toLowerCase();
  return token !== undefined && kinds.has(token) ? (token as FillKind) : undefined;
}

export const feature = defineFeature({
  id: "inline-menu",
  content() {
    for (const input of document.querySelectorAll("input")) {
      const kind = fillKind(input);
      if (kind !== undefined) {
        input.dataset["vaultFill"] = kind;
      }
    }
  },
});
