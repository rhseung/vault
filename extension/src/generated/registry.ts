// cargo xtask gen이 vault-core 레지스트리에서 만든다. 손으로 고치지 않는다.

export const OPS = [
  {
    "access": "write",
    "id": "item.create",
    "kind": "action",
    "summary": "Create an item"
  },
  {
    "access": "read",
    "id": "item.get",
    "kind": "query",
    "summary": "Show an item without its concealed values"
  }
] as const;

export type OpId = (typeof OPS)[number]["id"];

export const ITEM_TYPES = [
  {
    "id": "card",
    "cxf": "credit-card",
    "icon": "creditcard",
    "name": {
      "ko": "카드",
      "en": "Card"
    },
    "fields": [
      {
        "id": "number",
        "kind": "card-number",
        "fill": "cc-number",
        "label": {
          "ko": "카드 번호",
          "en": "Number"
        }
      },
      {
        "id": "holder",
        "kind": "text",
        "fill": "cc-name",
        "label": {
          "ko": "소유자",
          "en": "Cardholder"
        }
      },
      {
        "id": "expiry",
        "kind": "month-year",
        "fill": "cc-exp",
        "label": {
          "ko": "유효 기간",
          "en": "Expiry"
        }
      },
      {
        "id": "code",
        "kind": "concealed",
        "fill": "cc-csc",
        "label": {
          "ko": "CVC",
          "en": "Security code"
        }
      },
      {
        "id": "pin",
        "kind": "pin",
        "fill": null,
        "label": {
          "ko": "비밀번호 앞 두 자리",
          "en": "PIN"
        }
      }
    ]
  },
  {
    "id": "login",
    "cxf": "basic-auth",
    "icon": "key",
    "name": {
      "ko": "로그인",
      "en": "Login"
    },
    "fields": [
      {
        "id": "username",
        "kind": "username",
        "fill": "username",
        "label": {
          "ko": "아이디",
          "en": "Username"
        }
      },
      {
        "id": "password",
        "kind": "concealed",
        "fill": "current-password",
        "label": {
          "ko": "비밀번호",
          "en": "Password"
        }
      },
      {
        "id": "website",
        "kind": "url",
        "fill": null,
        "label": {
          "ko": "웹사이트",
          "en": "Website"
        }
      },
      {
        "id": "otp",
        "kind": "totp",
        "fill": "one-time-code",
        "label": {
          "ko": "일회용 코드",
          "en": "One-time code"
        }
      }
    ]
  }
] as const;

export type ItemTypeId = (typeof ITEM_TYPES)[number]["id"];

export const FILL_KINDS = [
  "cc-csc",
  "cc-exp",
  "cc-name",
  "cc-number",
  "current-password",
  "new-password",
  "one-time-code",
  "username"
] as const;

export type FillKind = (typeof FILL_KINDS)[number];
