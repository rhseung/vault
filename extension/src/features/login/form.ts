// 페이지의 로그인 폼을 찾고 값을 넣는다. 값은 화면에 그리지 않고 입력란에만 쓴다.

const drawn = (input: HTMLInputElement) => input.offsetParent !== null && input.type !== "hidden";
const visible = (input: HTMLInputElement) => !input.disabled && !input.readOnly && drawn(input);

// "비밀번호 보기"를 누르면 type이 text로 바뀐다. 그래도 비밀번호 칸으로 본다.
const passwords = new WeakSet<HTMLInputElement>();

export function passwordInputs(root: ParentNode = document): HTMLInputElement[] {
  return [...root.querySelectorAll<HTMLInputElement>("input")].filter((input) => {
    if (input.type === "password") {
      passwords.add(input);
    }
    return passwords.has(input) && visible(input);
  });
}

// 비밀번호 칸이 화면에서 모두 없어졌는지. 단일 페이지 앱은 로그인에 성공하면 폼을 치운다.
// 인증 코드 칸이 남아 있으면 로그인이 아직 끝나지 않은 것이다.
// 답을 기다리는 동안 칸을 disabled로 두는 폼이 많아, 쓸 수 있는지가 아니라 그려져 있는지만 본다.
export function formGone(): boolean {
  return ![...document.querySelectorAll<HTMLInputElement>("input")].some(
    (input) =>
      drawn(input) && (input.type === "password" || passwords.has(input) || oneTimeCode(input)),
  );
}

export function usernameInput(password: HTMLInputElement): HTMLInputElement | undefined {
  const scope = password.form ?? document;
  const candidates = [
    ...scope.querySelectorAll<HTMLInputElement>(
      'input[type="email"], input[type="text"], input[type="tel"], input:not([type])',
    ),
  ].filter((input) => visible(input) && !passwords.has(input));
  const named = candidates.find((input) =>
    /username|email|login|user|account|id$/i.test(
      `${input.autocomplete} ${input.name} ${input.id}`,
    ),
  );
  if (named !== undefined) {
    return named;
  }
  // 이름으로 못 찾으면 비밀번호 칸 바로 앞의 글자 칸을 쓴다.
  const before = candidates.filter(
    (input) => input.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING,
  );
  return before.at(-1);
}

// 아이디만 받고 다음 화면에서 비밀번호를 받는 로그인의 첫 화면.
export function identifierInput(root: ParentNode = document): HTMLInputElement | undefined {
  return [
    ...root.querySelectorAll<HTMLInputElement>(
      'input[type="email"], input[type="text"], input[type="tel"], input:not([type])',
    ),
  ]
    .filter(visible)
    .find(
      (input) =>
        /\b(username|email)\b/i.test(input.autocomplete) ||
        /^(username|email|login|identifier|userid|user_id|loginid|login_id|account)$/i.test(
          input.name,
        ) ||
        /^(username|email|identifier|login)$/i.test(input.id),
    );
}

const ONE_TIME = /one.?time|otp|totp|2fa|mfa|verification|auth.?code|security.?code/i;

function oneTimeCode(input: HTMLInputElement): boolean {
  if (input.autocomplete === "one-time-code") {
    return true;
  }
  const short = input.maxLength > 0 && input.maxLength <= 8;
  return short && ONE_TIME.test(`${input.name} ${input.id} ${input.placeholder}`);
}

export function codeInput(root: ParentNode = document): HTMLInputElement | undefined {
  return [...root.querySelectorAll<HTMLInputElement>("input")]
    .filter(visible)
    .find((input) => oneTimeCode(input));
}

// 누르면 로그인으로 이어질 만한 버튼. 취소나 비밀번호 보기는 제출이 아니다.
const ASIDE = /cancel|close|dismiss|\bback\b|forgot|취소|닫기|뒤로|이전|찾기|잊|지우기/i;

// ×처럼 글자 없이 기호만 있는 버튼은 이름이 없는 것과 같다.
function readable(button: HTMLElement): string {
  const name = label(button);
  return /[\p{L}\p{N}]/u.test(name) ? name : "";
}

export function submits(target: EventTarget | null): boolean {
  const button = target instanceof Element ? target.closest<HTMLElement>(BUTTONS) : null;
  if (button === null) {
    return false;
  }
  if (button.matches('button[type="submit"], input[type="submit"]')) {
    return true;
  }
  const name = readable(button);
  if (ASIDE.test(name) || REVEAL.test(name)) {
    return false;
  }
  if (name !== "") {
    return true;
  }
  // 이름 없는 버튼은 비밀번호 칸과 같은 폼을 실제로 제출하는 것만 친다.
  const form = button.matches("button:not([type])") ? (button as HTMLButtonElement).form : null;
  return form !== null && passwordInputs().some((input) => input.form === form);
}

// 제출한 뒤 로그인을 그만두는 클릭인지. 폼이 남아 있을 때 누른 이름 없는 버튼은 창을 닫는 ×로 본다.
export function abandons(target: EventTarget | null): boolean {
  const button = target instanceof Element ? target.closest<HTMLElement>(`a, ${BUTTONS}`) : null;
  if (button === null || submits(button)) {
    return false;
  }
  const name = readable(button);
  return ASIDE.test(name) || (name === "" && passwordInputs().length > 0);
}

// 사이트가 onclick으로 로그인을 거는 type="button"과 role="button"까지 버튼으로 본다.
const BUTTONS =
  'button, input[type="submit"], input[type="button"], input[type="image"], [role="button"], a[onclick], a[href^="javascript:"]';
const LOGIN = /^(log ?in|sign ?in|로그인|로그인하기)$/i;
const REVEAL = /show|hide|reveal|toggle|보기|숨기/i;

function labelled(element: HTMLElement, pattern: RegExp): boolean {
  const text = element instanceof HTMLInputElement ? element.value : element.textContent;
  return (
    pattern.test((text ?? "").trim()) ||
    pattern.test((element.getAttribute("aria-label") ?? "").trim())
  );
}

function label(element: HTMLElement): string {
  const value = element instanceof HTMLInputElement ? element.value : element.textContent;
  return `${value ?? ""} ${element.getAttribute("aria-label") ?? ""}`.trim();
}

function shown(element: HTMLElement): boolean {
  return element.offsetParent !== null && !REVEAL.test(label(element));
}

// 이름으로 아이디 칸임이 드러난 것만. 비밀번호 앞의 아무 글자 칸(검색창 등)은 치지 않는다.
function namedUsername(password: HTMLInputElement): HTMLInputElement | undefined {
  const scope = password.form ?? document;
  return [
    ...scope.querySelectorAll<HTMLInputElement>(
      'input[type="email"], input[type="text"], input[type="tel"], input:not([type])',
    ),
  ]
    .filter(visible)
    .find(
      (input) =>
        input.type === "email" ||
        /\b(username|email)\b/i.test(input.autocomplete) ||
        /username|email|login|userid|user_id|account/i.test(`${input.name} ${input.id}`),
    );
}

// 폼이 없으면 이름이 드러난 아이디 칸과 비밀번호 칸을 함께 감싼 범위에서 로그인 라벨 버튼만 누른다.
function looseButton(password: HTMLInputElement): HTMLElement | undefined {
  const username = namedUsername(password);
  if (username === undefined) {
    return undefined;
  }
  let scope = password.parentElement;
  while (scope !== null && !scope.contains(username)) {
    scope = scope.parentElement;
  }
  if (scope === null || scope === document.body || scope === document.documentElement) {
    return undefined;
  }
  return [...scope.querySelectorAll<HTMLElement>(BUTTONS)]
    .filter((b) => shown(b) && (b as HTMLButtonElement).disabled !== true)
    .find((b) => labelled(b, LOGIN));
}

// 사이트가 버튼 클릭에 로그인을 걸어 두는 일이 많아 로그인 라벨 버튼을 누른다. 하나뿐인 버튼이라도 라벨이 맞아야 한다
// (가입, 해지 폼도 칸 둘에 버튼 하나다). 그 버튼이 비활성이면 캡차나 검증을 기다리는 것이라 건드리지 않고,
// 프레임워크가 넣은 값을 상태에 반영할 틈을 준다.
// 아이디 칸이 없고 앞 화면에서 받은 아이디도 없으면 로그인 폼이 아니라 재확인 폼일 수 있어 제출하지 않는다.
export function submitAfterFill(password: HTMLInputElement, rememberedUser: boolean) {
  window.setTimeout(() => {
    const form = password.form;
    if (usernameInput(password) === undefined && !rememberedUser) {
      return;
    }
    if (form === null) {
      looseButton(password)?.click();
      return;
    }
    // form="…"으로 이어진 폼 밖 버튼까지 본다. 라벨 버튼이 없으면 제출하지 않는다(버튼 없는 폼을 그냥 보내면 가입 폼일 수도 있다).
    const outside =
      form.id === ""
        ? []
        : [...document.querySelectorAll<HTMLElement>(`[form="${CSS.escape(form.id)}"]`)];
    const buttons = [...form.querySelectorAll<HTMLElement>(BUTTONS), ...outside].filter(shown);
    // "확인", "계속" 같은 범용 라벨은 탈퇴, 결제 재확인, 가입 폼에도 있어 누르지 않는다.
    const chosen = buttons.find((b) => labelled(b, LOGIN));
    if (chosen !== undefined) {
      if ((chosen as HTMLButtonElement).disabled !== true) {
        chosen.click();
      }
    }
  }, 150);
}

// 프레임워크가 값 변경을 알아채도록 원래 setter로 쓰고 input·change 이벤트를 보낸다.
export function setValue(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  input.focus();
  setter?.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}
