// 페이지의 로그인 폼을 찾고 값을 넣는다. 값은 화면에 그리지 않고 입력란에만 쓴다.

const visible = (input: HTMLInputElement) =>
  !input.disabled && !input.readOnly && input.offsetParent !== null && input.type !== "hidden";

export function passwordInputs(root: ParentNode = document): HTMLInputElement[] {
  return [...root.querySelectorAll<HTMLInputElement>('input[type="password"]')].filter(visible);
}

export function usernameInput(password: HTMLInputElement): HTMLInputElement | undefined {
  const scope = password.form ?? document;
  const candidates = [
    ...scope.querySelectorAll<HTMLInputElement>(
      'input[type="email"], input[type="text"], input[type="tel"], input:not([type])',
    ),
  ].filter(visible);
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

export function codeInput(root: ParentNode = document): HTMLInputElement | undefined {
  return [...root.querySelectorAll<HTMLInputElement>("input")].filter(visible).find((input) => {
    if (input.autocomplete === "one-time-code") {
      return true;
    }
    const short = input.maxLength > 0 && input.maxLength <= 8;
    return short && ONE_TIME.test(`${input.name} ${input.id} ${input.placeholder}`);
  });
}

const SUBMIT = 'button[type="submit"], input[type="submit"], button:not([type])';
const LOGIN = /^(log ?in|sign ?in|로그인|로그인하기)$/i;
// 두 화면 로그인의 버튼이지만 재확인이나 결제 폼에도 흔한 라벨. 아이디 칸이 확실한 폼에서만 누른다.
const GENERIC = /^(continue|next|submit|계속|다음|확인)$/i;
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
  return [...scope.querySelectorAll<HTMLElement>('button, input[type="submit"], [role="button"]')]
    .filter((b) => shown(b) && (b as HTMLButtonElement).disabled !== true)
    .find((b) => labelled(b, LOGIN));
}

// 사이트가 버튼 클릭에 로그인을 걸어 두는 일이 많아 로그인 라벨 버튼을 누른다. 하나뿐인 버튼이라도 라벨이 맞아야 한다
// (가입, 해지 폼도 칸 둘에 버튼 하나다). 그 버튼이 비활성이면 캡차나 검증을 기다리는 것이라 건드리지 않고,
// 버튼이 아예 없을 때는 비밀번호가 URL에 실리지 않는 POST 폼만 제출한다. 프레임워크가 넣은 값을 상태에 반영할 틈을 준다.
// 아이디 칸이 없고 앞 화면에서 받은 아이디도 없으면 로그인 폼이 아니라 재확인 폼일 수 있어 제출하지 않는다.
export function submitAfterFill(password: HTMLInputElement, rememberedUser: boolean) {
  window.setTimeout(() => {
    const form = password.form;
    const named = namedUsername(password) !== undefined;
    if (usernameInput(password) === undefined && !rememberedUser) {
      return;
    }
    if (form === null) {
      looseButton(password)?.click();
      return;
    }
    const buttons = [...form.querySelectorAll<HTMLElement>(SUBMIT)].filter(shown);
    const chosen =
      buttons.find((b) => labelled(b, LOGIN)) ??
      (named || rememberedUser ? buttons.find((b) => labelled(b, GENERIC)) : undefined);
    if (chosen !== undefined) {
      if ((chosen as HTMLButtonElement).disabled !== true) {
        chosen.click();
      }
    } else if (buttons.length === 0 && form.method === "post" && named) {
      form.requestSubmit();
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
