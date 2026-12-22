import { ask, type PageField, type Reply } from "../../platform/bridge";
import { readSettings } from "../../platform/settings";
import { defineFeature } from "../feature";

import { apply, type Value } from "./apply";
import { type Control, describe, fillable, form } from "./collect";
import { Menu } from "./mount";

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
      if (open !== undefined) {
        open.active = index;
        render();
      }
    },
    onUnlock: () => void unlock(),
    onIgnore: () => void ignore(),
    onLearn: (save) => void learn(save),
  });
}

function show(
  target: Control,
  controls: Control[],
  fields: PageField[],
  plan: Plan | undefined,
  state: MenuState,
) {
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
      active: 0,
    };
  } else {
    Object.assign(open, { controls, fields, plan, state, active: 0 });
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

async function focus(target: Control) {
  if (!(await readSettings()).inlineMenu) {
    return;
  }
  const controls = form(target);
  const fields = controls.map(describe);
  const index = controls.indexOf(target);
  const reply = await ask({ kind: "candidates", fields });
  if (document.activeElement !== target) {
    return;
  }
  if ("error" in reply) {
    if (reply.error.code === "locked") {
      show(target, controls, fields, undefined, { kind: "locked", unlocking: false });
    }
    return;
  }
  const found = ok<Candidates>(reply);
  const plan = found?.fields[index];
  if (found === undefined || plan === undefined || plan.never || plan.keypad) {
    close();
    return;
  }
  if (found.lookalike !== null) {
    show(target, controls, fields, plan, { kind: "lookalike", imitates: found.lookalike });
    return;
  }
  if (
    plan.kind === "one-time-code" &&
    target.value === "" &&
    (await code(controls, fields, index))
  ) {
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
  show(target, controls, fields, plan, { kind: "items", sure, maybe });
}

async function pick(item: MenuItem, guessed: boolean) {
  const current = open;
  if (current === undefined) {
    return;
  }
  if (guessed && item.field !== undefined) {
    await fillValues(
      current.controls,
      await ask({
        kind: "fill",
        item: item.id,
        fields: current.fields,
        chosen: { index: current.index, field: item.field },
      }),
    );
    if (current.plan?.signature !== null && current.plan?.signature !== undefined) {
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
  current.state = { kind: "locked", unlocking: true };
  render();
  await ask({ kind: "unlock" });
  if (await waitForUnlock(Date.now() + UNLOCK_WAIT_MS)) {
    current.target.focus();
    await focus(current.target);
  } else {
    close();
  }
}

function key(event: KeyboardEvent) {
  if (open === undefined) {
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
    open.active = (open.active - 1 + list.length) % list.length;
    render();
  } else if (event.key === "Enter" && open.state.kind === "locked") {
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
  event.preventDefault();
  event.stopPropagation();
}

export const feature = defineFeature({
  id: "inline-menu",
  content() {
    document.addEventListener(
      "focusin",
      (event) => {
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
          open !== undefined &&
          event.target === open.target &&
          !open.menu.contains(event.relatedTarget)
        ) {
          close();
        }
      },
      true,
    );
    document.addEventListener("keydown", key, true);
  },
});
