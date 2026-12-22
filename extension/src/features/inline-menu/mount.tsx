import { createRoot, type Root } from "react-dom/client";

import base from "../../ui/base.css?inline";
import menuStyle from "../../ui/inline-menu.css?inline";
import { InlineMenu, type MenuState } from "../../ui/InlineMenu";

type Handlers = Omit<Parameters<typeof InlineMenu>[0], "state" | "active">;

// 페이지 CSS가 메뉴를 건드리지 않도록 그림자 루트 안에 그린다. 토큰의 :root는 그림자 루트에서 :host로 바꾼다.
export class Menu {
  private host = document.createElement("vault-inline-menu");
  private root: Root;
  private anchor: Element;
  private reposition = () => this.place();

  constructor(anchor: Element) {
    this.anchor = anchor;
    const shadow = this.host.attachShadow({ mode: "closed" });
    const style = document.createElement("style");
    style.textContent = `${base}\n${menuStyle}`.replaceAll(":root", ":host");
    const mountPoint = document.createElement("div");
    shadow.append(style, mountPoint);
    Object.assign(this.host.style, {
      position: "fixed",
      zIndex: "2147483647",
      top: "0",
      left: "0",
    });
    document.documentElement.append(this.host);
    this.root = createRoot(mountPoint);
    this.place();
    window.addEventListener("scroll", this.reposition, true);
    window.addEventListener("resize", this.reposition);
  }

  contains(node: EventTarget | null): boolean {
    return node === this.host;
  }

  render(state: MenuState, active: number, handlers: Handlers) {
    this.root.render(<InlineMenu state={state} active={active} {...handlers} />);
  }

  private place() {
    const box = this.anchor.getBoundingClientRect();
    this.host.style.transform = `translate(${Math.round(box.left)}px, ${Math.round(box.bottom + 4)}px)`;
  }

  close() {
    window.removeEventListener("scroll", this.reposition, true);
    window.removeEventListener("resize", this.reposition);
    this.root.unmount();
    this.host.remove();
  }
}
