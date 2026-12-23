import { ask, type PageField, type Reply } from "../../platform/bridge";
import { readSettings } from "../../platform/settings";
import { defineFeature } from "../feature";

import { apply, type Value } from "./apply";
import { type Control, describe, fillable, form } from "./collect";
import { Menu } from "./mount";

import type { GeneratedPassword } from "../../ui/Generated";
import type { MenuItem, MenuState } from "../../ui/InlineMenu";

type Plan = { kind: string | null; keypad: boolean; never: boolean; signature: string | null };
type Candidate = {
  id: string;
  title: string;
  subtitle: string | null;
  fields: { index: number; field: string; sure: boolean }[];
};
type Candidates = { fields: Plan[]; items: Candidate[]; lookalike: string | null };

type Open = {
  menu: Menu;
  target: Control;
  controls: Control[];
  fields: PageField[];
  index: number;
  plan: Plan | undefined;
  state: MenuState;
  active: number;
  picked?: MenuItem;
};

const UNLOCK_WAIT_MS = 30_000;

let open: Open | undefined;
let filling = false;
// 맥 앱의 승인 패널이 포커스를 가져가는 동안에는 메뉴를 닫거나 새로 열지 않는다. 그래야 승인 뒤 학습 단계가 이어진다.
let waiting = false;

function ok<T>(reply: Reply): T | undefined {
  return "ok" in reply ? (reply.ok as T) : undefined;
}

function close() {
  open?.menu.close();
  open = undefined;
}

function rows(state: MenuState): MenuItem[] {
  return state.kind === "items" ? [...state.sure, ...state.maybe] : [];
}

function render() {
  if (open === undefined) {
    return;
  }
  open.menu.render(open.state, open.active, {
    onPick: (item, guessed) => void pick(item, guessed),
    onHover: (index) => {
      // 메뉴가 멈춰 있는 포인터 밑에 뜨기만 해도 불리므로, 고르지 않은 상태를 바꾸지 않는다.
      if (open !== undefined && open.active >= 0) {
        open.active = index;
        render();
      }
    },
    onUnlock: () => void unlock(),
    onIgnore: () => void ignore(),
    onLearn: (save) => void learn(save),
    onGenerated: (value) => useGenerated(value),
  });
}

// 새 비밀번호 칸이 비어 있으면 금고가 잠겨 있어도 만든 비밀번호를 내놓는다. 생성은 맥 앱이 한다.
function wantsNewPassword(target: Control, controls: Control[], plan: Plan | undefined): boolean {
  if (!(target instanceof HTMLInputElement) || target.type !== "password" || target.value !== "") {
    return false;
  }
  if (plan !== undefined) {
    return plan.kind === "new-password";
  }
  if (/new-password/i.test(target.autocomplete)) {
    return true;
  }
  const passwords = controls.filter((c) => c instanceof HTMLInputElement && c.type === "password");
  return passwords.length === 2 && passwords[0] === target;
}

async function suggest(
  target: Control,
  controls: Control[],
  fields: PageField[],
  plan: Plan | undefined,
): Promise<boolean> {
  const rules = target.getAttribute("passwordrules") ?? undefined;
  const reply = await ask({ kind: "passwords", ...(rules === undefined ? {} : { rules }) });
  const passwords = ok<{ passwords: GeneratedPassword[] }>(reply)?.passwords ?? [];
  if (passwords.length === 0 || document.activeElement !== target || typed(target)) {
    return false;
  }
  show(target, controls, fields, plan, { kind: "generate", passwords });
  return true;
}

// 원래 setter로 써야 프레임워크가 값 변경을 알아챈다. 확인 칸도 같은 값으로 채운다.
function useGenerated(value: string) {
  const current = open;
  if (current === undefined) {
    return;
  }
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  filling = true;
  try {
    for (const control of current.controls.slice(current.index)) {
      if (
        control instanceof HTMLInputElement &&
        control.type === "password" &&
        control.value === ""
      ) {
        setter?.call(control, value);
        control.dispatchEvent(new Event("input", { bubbles: true }));
        control.dispatchEvent(new Event("change", { bubbles: true }));
      }
    }
  } finally {
    filling = false;
  }
  close();
}

const typed = (target: Control) => target instanceof HTMLInputElement && target.value !== "";

function show(
  target: Control,
  controls: Control[],
  fields: PageField[],
  plan: Plan | undefined,
  state: MenuState,
  asked = false,
) {
  // 이미 값이 있는 칸의 Enter는 폼 제출이다. 화살표로 고르기 전에는 어느 줄도 고르지 않은 상태로 둔다.
  const active = typed(target) && !asked ? -1 : 0;
  if (open?.target !== target) {
    close();
    open = {
      menu: new Menu(target),
      target,
      controls,
      fields,
      index: controls.indexOf(target),
      plan,
      state,
      active,
    };
  } else {
    Object.assign(open, { controls, fields, plan, state, active });
  }
  render();
}

function sameFields(a: Candidate, index: number) {
  return a.fields.find((f) => f.index === index);
}

async function fillValues(controls: Control[], reply: Reply) {
  const values = ok<{ values: Value[] }>(reply)?.values ?? [];
  filling = true;
  try {
    apply(controls, values);
  } finally {
    filling = false;
  }
  return values.length;
}

// 로그인한 뒤 코드 칸이 나오면 같은 항목의 일회용 코드를 바로 넣는다.
async function code(controls: Control[], fields: PageField[], index: number): Promise<boolean> {
  return (await fillValues(controls, await ask({ kind: "code", fields, index }))) > 0;
}

// asked는 화살표나 잠금 해제로 직접 부른 것, cleared는 칸을 비워 다시 여는 것이다.
async function focus(target: Control, from: "focus" | "asked" | "cleared" = "focus") {
  const asked = from === "asked";
  if (!(await readSettings()).inlineMenu) {
    return;
  }
  const controls = form(target);
  const fields = controls.map(describe);
  const index = controls.indexOf(target);
  const before = target.value;
  // 답을 기다리는 동안 다른 칸으로 옮겼거나 직접 치기 시작했으면 메뉴를 열지 않는다.
  const left = () =>
    document.activeElement !== target || (typed(target) && target.value !== before);
  // 비밀번호가 이미 있으면 다음은 로그인 버튼이라 가리지 않는다. 아래 화살표로 부르면 연다.
  const quiet =
    !asked && target instanceof HTMLInputElement && target.type === "password" && typed(target);
  const reply = await ask({ kind: "candidates", fields });
  if (document.activeElement !== target) {
    return;
  }
  if ("error" in reply) {
    if (reply.error.code === "locked") {
      if (
        wantsNewPassword(target, controls, undefined) &&
        (await suggest(target, controls, fields, undefined))
      ) {
        return;
      }
      if (!quiet && !left()) {
        show(target, controls, fields, undefined, { kind: "locked", unlocking: false }, asked);
      }
    }
    return;
  }
  const found = ok<Candidates>(reply);
  const plan = found?.fields[index];
  if (plan !== undefined && wantsNewPassword(target, controls, plan)) {
    await suggest(target, controls, fields, plan);
    return;
  }
  if (found === undefined || plan === undefined || plan.never || plan.keypad) {
    close();
    return;
  }
  if (found.lookalike !== null) {
    show(target, controls, fields, plan, { kind: "lookalike", imitates: found.lookalike });
    return;
  }
  // 넣어 준 코드를 지운 것은 다른 코드를 치려는 것이라 다시 채우지 않는다.
  if (
    from !== "cleared" &&
    plan.kind === "one-time-code" &&
    target.value === "" &&
    (await code(controls, fields, index))
  ) {
    close();
    return;
  }
  if (left()) {
    return;
  }
  if (quiet) {
    close();
    return;
  }
  const sure: MenuItem[] = [];
  const maybe: MenuItem[] = [];
  for (const item of found.items) {
    const at = sameFields(item, index);
    if (at === undefined) {
      continue;
    }
    const row: MenuItem = { id: item.id, title: item.title, field: at.field };
    if (item.subtitle !== null) {
      row.subtitle = item.subtitle;
    }
    (at.sure ? sure : maybe).push(row);
  }
  if (sure.length + maybe.length === 0) {
    close();
    return;
  }
  show(target, controls, fields, plan, { kind: "items", sure, maybe }, asked);
}

async function pick(item: MenuItem, guessed: boolean) {
  const current = open;
  // 승인을 기다리는 동안 다시 누르면 같은 승인 창이 쌓인다.
  if (current === undefined || waiting) {
    return;
  }
  waiting = true;
  try {
    await picking(current, item, guessed);
  } finally {
    waiting = false;
  }
}

async function picking(current: Open, item: MenuItem, guessed: boolean) {
  if (guessed && item.field !== undefined) {
    // 거절하거나 넣을 값이 없으면 그 칸을 이 사이트 규칙으로 기억하지 않는다.
    const filled = await fillValues(
      current.controls,
      await ask({
        kind: "fill",
        item: item.id,
        fields: current.fields,
        chosen: { index: current.index, field: item.field },
      }),
    );
    if (filled > 0 && current.plan?.signature !== null && current.plan?.signature !== undefined) {
      current.picked = item;
      current.state = { kind: "learn" };
      render();
      return;
    }
  } else {
    const only = current.controls.map((_, i) => i);
    await fillValues(
      current.controls,
      await ask({ kind: "fill", item: item.id, fields: current.fields, only }),
    );
  }
  close();
}

async function learn(save: boolean) {
  const current = open;
  const signature = current?.plan?.signature;
  if (
    save &&
    current?.picked?.field !== undefined &&
    signature !== null &&
    signature !== undefined
  ) {
    await ask({ kind: "learn", signature, item: current.picked.id, field: current.picked.field });
  }
  close();
}

async function ignore() {
  const signature = open?.plan?.signature;
  if (signature !== null && signature !== undefined) {
    await ask({ kind: "ignore", signature });
  }
  close();
}

async function waitForUnlock(deadline: number): Promise<boolean> {
  const reply = await ask({ kind: "candidates", fields: [] });
  if (!("error" in reply)) {
    return true;
  }
  if (reply.error.code !== "locked" || Date.now() >= deadline) {
    return false;
  }
  await new Promise((resolve) => setTimeout(resolve, 1000));
  return waitForUnlock(deadline);
}

// 잠금 해제는 맥 앱이 Touch ID로 처리한다. 풀리면 같은 칸의 메뉴를 다시 연다.
async function unlock() {
  const current = open;
  if (current === undefined) {
    return;
  }
  const before = current.target.value;
  current.state = { kind: "locked", unlocking: true };
  render();
  await ask({ kind: "unlock" });
  const unlocked = await waitForUnlock(Date.now() + UNLOCK_WAIT_MS);
  if (unlocked && current.target.isConnected && current.target.value === before) {
    current.target.focus();
    await focus(current.target, "asked");
  } else if (open === current) {
    close();
  }
}

function keyInGenerator(event: KeyboardEvent, current: Open, passwords: GeneratedPassword[]) {
  if (event.key === "Escape") {
    close();
  } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    const step = event.key === "ArrowDown" ? 1 : passwords.length - 1;
    current.active = (current.active + step) % passwords.length;
    render();
  } else if (event.key === "Enter" && passwords[current.active] !== undefined) {
    useGenerated((passwords[current.active] as GeneratedPassword).value);
  } else {
    return;
  }
  consume(event);
}

// 로그인 패널도 window에서 같은 키를 듣는다. 칸 옆 메뉴가 먼저 받고 거기까지 가지 않게 한다.
function consume(event: KeyboardEvent) {
  event.preventDefault();
  event.stopImmediatePropagation();
}

function key(event: KeyboardEvent) {
  if (open === undefined) {
    const target = event.target;
    if (
      event.key === "ArrowDown" &&
      !waiting &&
      target instanceof HTMLInputElement &&
      target.type === "password" &&
      fillable(target)
    ) {
      void focus(target, "asked");
    }
    return;
  }
  if (open.state.kind === "generate") {
    keyInGenerator(event, open, open.state.passwords);
    return;
  }
  const list = rows(open.state);
  const digit = /^Digit([1-9])$/.exec(event.code)?.[1];
  if (event.key === "Escape") {
    close();
  } else if (event.key === "ArrowDown" && list.length > 0) {
    open.active = (open.active + 1) % list.length;
    render();
  } else if (event.key === "ArrowUp" && list.length > 0) {
    open.active = (Math.max(open.active, 0) - 1 + list.length) % list.length;
    render();
  } else if (event.key === "ArrowDown" && open.state.kind === "locked") {
    open.active = 0;
    render();
  } else if (event.key === "Enter" && open.state.kind === "locked" && open.active === 0) {
    void unlock();
  } else if (event.key === "Enter" && list[open.active] !== undefined) {
    const item = list[open.active] as MenuItem;
    void pick(item, open.state.kind === "items" && open.active >= open.state.sure.length);
  } else if (
    (event.metaKey || event.ctrlKey) &&
    digit !== undefined &&
    list[Number(digit) - 1] !== undefined
  ) {
    const index = Number(digit) - 1;
    void pick(
      list[index] as MenuItem,
      open.state.kind === "items" && index >= open.state.sure.length,
    );
  } else {
    return;
  }
  consume(event);
}

// 직접 치기 시작하면 메뉴를 닫아 Enter와 그 아래 버튼을 돌려주고, 칸을 비우면 다시 연다.
function input(event: Event) {
  const target = event.target;
  if (filling || waiting || !event.isTrusted || !(target instanceof HTMLInputElement)) {
    return;
  }
  if (target.value === "") {
    if (open === undefined && fillable(target)) {
      void focus(target, "cleared");
    }
  } else if (
    open?.target === target &&
    (open.state.kind === "items" || open.state.kind === "locked" || open.state.kind === "generate")
  ) {
    close();
  }
}

export const feature = defineFeature({
  id: "inline-menu",
  content() {
    document.addEventListener(
      "focusin",
      (event) => {
        if (waiting) {
          return;
        }
        if (!filling && fillable(event.target)) {
          void focus(event.target);
        } else if (open !== undefined && !open.menu.contains(event.target)) {
          close();
        }
      },
      true,
    );
    document.addEventListener(
      "focusout",
      (event) => {
        if (
          !waiting &&
          open !== undefined &&
          event.target === open.target &&
          !open.menu.contains(event.relatedTarget)
        ) {
          close();
        }
      },
      true,
    );
    document.addEventListener("input", input, true);
    window.addEventListener("keydown", key, true);
  },
});
