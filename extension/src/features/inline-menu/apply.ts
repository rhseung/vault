import type { Control } from "./collect";

export type Value = { index: number; field: string; text?: string; pick?: number };

// 프레임워크가 쓰는 값 감시(React 등)를 거치려면 원래 setter로 넣고 input·change를 보낸다.
function write(input: HTMLInputElement, text: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  input.focus();
  setter?.call(input, text);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

export function apply(controls: Control[], values: Value[]) {
  for (const value of values) {
    const control = controls[value.index];
    if (control instanceof HTMLSelectElement && value.pick !== undefined) {
      control.selectedIndex = value.pick;
      control.dispatchEvent(new Event("change", { bubbles: true }));
    } else if (control instanceof HTMLInputElement && value.text !== undefined) {
      write(control, value.text);
    }
  }
}
