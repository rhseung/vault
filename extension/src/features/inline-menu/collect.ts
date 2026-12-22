import type { PageField } from "../../platform/bridge";

export type Control = HTMLInputElement | HTMLSelectElement;

const SKIPPED = new Set([
  "hidden",
  "submit",
  "button",
  "reset",
  "image",
  "file",
  "checkbox",
  "radio",
  "range",
  "color",
]);

function visible(element: HTMLElement): boolean {
  const box = element.getBoundingClientRect();
  return box.width > 0 && box.height > 0 && getComputedStyle(element).visibility !== "hidden";
}

export function fillable(target: EventTarget | null): target is Control {
  if (target instanceof HTMLSelectElement) {
    return !target.disabled;
  }
  return target instanceof HTMLInputElement && !SKIPPED.has(target.type) && !target.disabled;
}

function text(element: Element | null | undefined): string | undefined {
  const value = element?.textContent?.replace(/\s+/g, " ").trim();
  return value === undefined || value === "" ? undefined : value;
}

// 라벨은 for 연결, 감싼 label, aria-labelledby 순으로 찾는다. 표 모양 폼은 같은 줄의 머리 칸을 라벨로 본다.
function label(control: Control): string | undefined {
  const linked = control.labels?.[0];
  if (linked !== undefined) {
    return text(linked);
  }
  const by = control.getAttribute("aria-labelledby");
  if (by !== null) {
    return text(document.getElementById(by.split(/\s+/)[0] ?? ""));
  }
  const row = control.closest("tr");
  return row === null ? undefined : text(row.querySelector("th"));
}

function attribute(control: Control, name: string): string | undefined {
  const value = control.getAttribute(name)?.trim();
  return value === undefined || value === "" ? undefined : value;
}

export function describe(control: Control): PageField {
  const field: PageField = {};
  const set = <K extends keyof PageField>(key: K, value: PageField[K] | undefined) => {
    if (value !== undefined) {
      field[key] = value;
    }
  };
  set("autocomplete", attribute(control, "autocomplete"));
  set("type", control instanceof HTMLSelectElement ? control.type : control.type || "text");
  set("name", attribute(control, "name"));
  set("id", attribute(control, "id"));
  set("label", label(control));
  set("aria_label", attribute(control, "aria-label"));
  set("placeholder", attribute(control, "placeholder"));
  set("class", attribute(control, "class"));
  if (control instanceof HTMLInputElement) {
    set("maxlength", control.maxLength > 0 ? control.maxLength : undefined);
    set("readonly", control.readOnly || undefined);
  } else {
    field.options = Array.from(control.options, (option) => ({
      value: option.value,
      text: option.text.trim(),
    }));
  }
  return field;
}

// 폼이 없는 페이지도 많아 폼 요소가 없으면 문서 전체의 칸을 한 묶음으로 본다.
export function form(control: Control): Control[] {
  const root: ParentNode = control.form ?? document;
  return Array.from(root.querySelectorAll<Control>("input, select")).filter(
    (element) => fillable(element) && (element === control || visible(element)),
  );
}
