// cargo xtask gen이 vault-core 레지스트리에서 만든다. 손으로 고치지 않는다.

export const OPS = [
  {
    "access": "write",
    "id": "item.add-field",
    "kind": "action",
    "summary": "Add a field to an item"
  },
  {
    "access": "write",
    "id": "item.add-section",
    "kind": "action",
    "summary": "Add a section to an item"
  },
  {
    "access": "write",
    "id": "item.create",
    "kind": "action",
    "summary": "Create an item"
  },
  {
    "access": "write",
    "id": "item.edit-field",
    "kind": "action",
    "summary": "Change a field's value, label, kind or protection"
  },
  {
    "access": "write",
    "id": "item.edit-section",
    "kind": "action",
    "summary": "Rename a section"
  },
  {
    "access": "read",
    "id": "item.get",
    "kind": "query",
    "summary": "Show an item without its concealed values"
  },
  {
    "access": "write",
    "id": "item.move-field",
    "kind": "action",
    "summary": "Move a field within or between sections"
  },
  {
    "access": "write",
    "id": "item.move-section",
    "kind": "action",
    "summary": "Move a section"
  },
  {
    "access": "write",
    "id": "item.remove-field",
    "kind": "action",
    "summary": "Remove a field from an item"
  },
  {
    "access": "write",
    "id": "item.remove-section",
    "kind": "action",
    "summary": "Remove a section and the fields in it"
  },
  {
    "access": "reveal",
    "id": "ref.read",
    "kind": "query",
    "summary": "Read the value a vault:// reference points to"
  }
] as const;

export type OpId = (typeof OPS)[number]["id"];

export const ITEM_TYPES = [
  {
    "id": "api-token",
    "cxf": [
      "api-key",
      "note"
    ],
    "icon": "chevron.left.forwardslash.chevron.right",
    "name": {
      "ko": "API 토큰",
      "en": "API token"
    },
    "sections": [],
    "fields": [
      {
        "id": "service",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "서비스",
          "en": "Service"
        }
      },
      {
        "id": "token",
        "kind": "concealed",
        "fill": null,
        "cxf": "api-key.key",
        "section": null,
        "label": {
          "ko": "토큰",
          "en": "Token"
        }
      },
      {
        "id": "scopes",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "범위",
          "en": "Scopes"
        }
      },
      {
        "id": "expiry-date",
        "kind": "date",
        "fill": null,
        "cxf": "api-key.expiryDate",
        "section": null,
        "label": {
          "ko": "만료일",
          "en": "Expires"
        }
      },
      {
        "id": "url",
        "kind": "url",
        "fill": null,
        "cxf": "api-key.url",
        "section": null,
        "label": {
          "ko": "발급 URL",
          "en": "Issued at"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "bank-account",
    "cxf": [
      "custom-fields",
      "note"
    ],
    "icon": "building.columns",
    "name": {
      "ko": "은행 계좌",
      "en": "Bank account"
    },
    "sections": [],
    "fields": [
      {
        "id": "bank",
        "kind": "choice",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "은행",
          "en": "Bank"
        }
      },
      {
        "id": "number",
        "kind": "text",
        "fill": "bank-account",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "계좌번호",
          "en": "Account number"
        }
      },
      {
        "id": "holder",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "예금주",
          "en": "Account holder"
        }
      },
      {
        "id": "password",
        "kind": "pin",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "계좌 비밀번호",
          "en": "PIN"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "blank",
    "cxf": [
      "custom-fields"
    ],
    "icon": "square.dashed",
    "name": {
      "ko": "빈 아이템",
      "en": "Blank"
    },
    "sections": [],
    "fields": []
  },
  {
    "id": "card",
    "cxf": [
      "credit-card",
      "note"
    ],
    "icon": "creditcard",
    "name": {
      "ko": "카드",
      "en": "Card"
    },
    "sections": [],
    "fields": [
      {
        "id": "holder",
        "kind": "text",
        "fill": "cc-name",
        "cxf": "credit-card.fullName",
        "section": null,
        "label": {
          "ko": "명의",
          "en": "Cardholder"
        }
      },
      {
        "id": "number",
        "kind": "card-number",
        "fill": "cc-number",
        "cxf": "credit-card.number",
        "section": null,
        "label": {
          "ko": "카드 번호",
          "en": "Number"
        }
      },
      {
        "id": "expiry",
        "kind": "month-year",
        "fill": "cc-exp",
        "cxf": "credit-card.expiryDate",
        "section": null,
        "label": {
          "ko": "유효 기간",
          "en": "Expiry"
        }
      },
      {
        "id": "code",
        "kind": "concealed",
        "fill": "cc-csc",
        "cxf": "credit-card.verificationNumber",
        "section": null,
        "label": {
          "ko": "CVC",
          "en": "Security code"
        }
      },
      {
        "id": "issuer",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "카드사",
          "en": "Issuer"
        }
      },
      {
        "id": "pin",
        "kind": "pin",
        "fill": null,
        "cxf": "credit-card.pin",
        "section": null,
        "label": {
          "ko": "비밀번호 앞 두 자리",
          "en": "PIN"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "database",
    "cxf": [
      "custom-fields",
      "note"
    ],
    "icon": "cylinder",
    "name": {
      "ko": "데이터베이스",
      "en": "Database"
    },
    "sections": [
      {
        "id": "ssl",
        "label": {
          "ko": "SSL",
          "en": "SSL"
        }
      },
      {
        "id": "ssh",
        "label": {
          "ko": "SSH 터널",
          "en": "SSH tunnel"
        }
      }
    ],
    "fields": [
      {
        "id": "engine",
        "kind": "choice",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "종류",
          "en": "Engine"
        }
      },
      {
        "id": "environment",
        "kind": "choice",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "환경",
          "en": "Environment"
        }
      },
      {
        "id": "host",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "호스트",
          "en": "Host"
        }
      },
      {
        "id": "port",
        "kind": "number",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "포트",
          "en": "Port"
        }
      },
      {
        "id": "user",
        "kind": "username",
        "fill": "username",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "사용자",
          "en": "User"
        }
      },
      {
        "id": "password",
        "kind": "password",
        "fill": "current-password",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "비밀번호",
          "en": "Password"
        }
      },
      {
        "id": "database",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "DB 이름",
          "en": "Database"
        }
      },
      {
        "id": "path",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "소켓 또는 파일 경로",
          "en": "Socket or file path"
        }
      },
      {
        "id": "ssl-mode",
        "kind": "choice",
        "fill": null,
        "cxf": null,
        "section": "ssl",
        "label": {
          "ko": "SSL 모드",
          "en": "SSL mode"
        }
      },
      {
        "id": "ca-certificate",
        "kind": "file",
        "fill": null,
        "cxf": null,
        "section": "ssl",
        "label": {
          "ko": "CA 인증서",
          "en": "CA certificate"
        }
      },
      {
        "id": "client-certificate",
        "kind": "file",
        "fill": null,
        "cxf": null,
        "section": "ssl",
        "label": {
          "ko": "클라이언트 인증서",
          "en": "Client certificate"
        }
      },
      {
        "id": "client-key",
        "kind": "file",
        "fill": null,
        "cxf": null,
        "section": "ssl",
        "label": {
          "ko": "클라이언트 키",
          "en": "Client key"
        }
      },
      {
        "id": "ssh-host",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": "ssh",
        "label": {
          "ko": "호스트",
          "en": "Host"
        }
      },
      {
        "id": "ssh-port",
        "kind": "number",
        "fill": null,
        "cxf": null,
        "section": "ssh",
        "label": {
          "ko": "포트",
          "en": "Port"
        }
      },
      {
        "id": "ssh-user",
        "kind": "username",
        "fill": null,
        "cxf": null,
        "section": "ssh",
        "label": {
          "ko": "사용자",
          "en": "User"
        }
      },
      {
        "id": "ssh-password",
        "kind": "password",
        "fill": null,
        "cxf": null,
        "section": "ssh",
        "label": {
          "ko": "비밀번호",
          "en": "Password"
        }
      },
      {
        "id": "ssh-key",
        "kind": "reference",
        "fill": null,
        "cxf": null,
        "section": "ssh",
        "label": {
          "ko": "SSH 키",
          "en": "SSH key"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "drivers-license",
    "cxf": [
      "drivers-license"
    ],
    "icon": "car",
    "name": {
      "ko": "운전면허증",
      "en": "Driver's license"
    },
    "sections": [],
    "fields": [
      {
        "id": "name",
        "kind": "text",
        "fill": null,
        "cxf": "drivers-license.fullName",
        "section": null,
        "label": {
          "ko": "이름",
          "en": "Name"
        }
      },
      {
        "id": "birthday",
        "kind": "date",
        "fill": null,
        "cxf": "drivers-license.birthDate",
        "section": null,
        "label": {
          "ko": "생년월일",
          "en": "Birthday"
        }
      },
      {
        "id": "number",
        "kind": "text",
        "fill": null,
        "cxf": "drivers-license.licenseNumber",
        "section": null,
        "label": {
          "ko": "면허 번호",
          "en": "License number"
        }
      },
      {
        "id": "class",
        "kind": "text",
        "fill": null,
        "cxf": "drivers-license.licenseClass",
        "section": null,
        "label": {
          "ko": "종류",
          "en": "Class"
        }
      },
      {
        "id": "serial",
        "kind": "concealed",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "암호일련번호",
          "en": "Serial code"
        }
      },
      {
        "id": "issue-date",
        "kind": "date",
        "fill": null,
        "cxf": "drivers-license.issueDate",
        "section": null,
        "label": {
          "ko": "발급일",
          "en": "Issued"
        }
      },
      {
        "id": "renewal-date",
        "kind": "date",
        "fill": null,
        "cxf": "drivers-license.expiryDate",
        "section": null,
        "label": {
          "ko": "갱신일",
          "en": "Renewal"
        }
      },
      {
        "id": "issuer",
        "kind": "text",
        "fill": null,
        "cxf": "drivers-license.issuingAuthority",
        "section": null,
        "label": {
          "ko": "발급 기관",
          "en": "Issued by"
        }
      },
      {
        "id": "photo",
        "kind": "file",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "사진",
          "en": "Photo"
        }
      }
    ]
  },
  {
    "id": "env-bundle",
    "cxf": [
      "custom-fields"
    ],
    "icon": "terminal",
    "name": {
      "ko": "환경 변수 묶음",
      "en": "Environment variables"
    },
    "sections": [],
    "fields": [
      {
        "id": "project",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "프로젝트",
          "en": "Project"
        }
      },
      {
        "id": "profile",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "환경 프로필",
          "en": "Profile"
        }
      },
      {
        "id": "variables",
        "kind": "key-value",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "변수",
          "en": "Variables"
        }
      }
    ]
  },
  {
    "id": "identity",
    "cxf": [
      "person-name",
      "address"
    ],
    "icon": "person.text.rectangle",
    "name": {
      "ko": "신원",
      "en": "Identity"
    },
    "sections": [
      {
        "id": "address",
        "label": {
          "ko": "주소",
          "en": "Address"
        }
      }
    ],
    "fields": [
      {
        "id": "family-name",
        "kind": "text",
        "fill": "family-name",
        "cxf": "person-name.surname",
        "section": null,
        "label": {
          "ko": "성",
          "en": "Last name"
        }
      },
      {
        "id": "given-name",
        "kind": "text",
        "fill": "given-name",
        "cxf": "person-name.given",
        "section": null,
        "label": {
          "ko": "이름",
          "en": "First name"
        }
      },
      {
        "id": "family-name-latin",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "영문 성",
          "en": "Last name in English"
        }
      },
      {
        "id": "given-name-latin",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "영문 이름",
          "en": "First name in English"
        }
      },
      {
        "id": "birthday",
        "kind": "date",
        "fill": "bday",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "생년월일",
          "en": "Birthday"
        }
      },
      {
        "id": "phone",
        "kind": "phone",
        "fill": "tel",
        "cxf": "address.tel",
        "section": null,
        "label": {
          "ko": "휴대폰",
          "en": "Phone"
        }
      },
      {
        "id": "email",
        "kind": "email",
        "fill": "email",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "이메일",
          "en": "Email"
        }
      },
      {
        "id": "postal-code",
        "kind": "text",
        "fill": "postal-code",
        "cxf": "address.postalCode",
        "section": "address",
        "label": {
          "ko": "우편번호",
          "en": "Postal code"
        }
      },
      {
        "id": "address",
        "kind": "text",
        "fill": "street-address",
        "cxf": "address.streetAddress",
        "section": "address",
        "label": {
          "ko": "주소",
          "en": "Address"
        }
      },
      {
        "id": "address-detail",
        "kind": "text",
        "fill": "address-line2",
        "cxf": null,
        "section": "address",
        "label": {
          "ko": "상세주소",
          "en": "Address line 2"
        }
      },
      {
        "id": "address-latin",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": "address",
        "label": {
          "ko": "영문 주소",
          "en": "Address in English"
        }
      },
      {
        "id": "country",
        "kind": "country",
        "fill": null,
        "cxf": "address.country",
        "section": "address",
        "label": {
          "ko": "국가",
          "en": "Country"
        }
      }
    ]
  },
  {
    "id": "login",
    "cxf": [
      "basic-auth",
      "totp",
      "passkey",
      "note"
    ],
    "icon": "key",
    "name": {
      "ko": "로그인",
      "en": "Login"
    },
    "sections": [
      {
        "id": "two-factor",
        "label": {
          "ko": "2단계 인증",
          "en": "Two-factor authentication"
        }
      }
    ],
    "fields": [
      {
        "id": "username",
        "kind": "username",
        "fill": "username",
        "cxf": "basic-auth.username",
        "section": null,
        "label": {
          "ko": "아이디",
          "en": "Username"
        }
      },
      {
        "id": "password",
        "kind": "password",
        "fill": "current-password",
        "cxf": "basic-auth.password",
        "section": null,
        "label": {
          "ko": "비밀번호",
          "en": "Password"
        }
      },
      {
        "id": "website",
        "kind": "url",
        "fill": null,
        "cxf": "scope.urls",
        "section": null,
        "label": {
          "ko": "웹사이트",
          "en": "Website"
        }
      },
      {
        "id": "otp",
        "kind": "totp",
        "fill": "one-time-code",
        "cxf": "totp",
        "section": "two-factor",
        "label": {
          "ko": "일회용 코드",
          "en": "One-time code"
        }
      },
      {
        "id": "recovery-codes",
        "kind": "recovery-codes",
        "fill": null,
        "cxf": null,
        "section": "two-factor",
        "label": {
          "ko": "복구 코드",
          "en": "Recovery codes"
        }
      },
      {
        "id": "passkey",
        "kind": "passkey",
        "fill": null,
        "cxf": "passkey",
        "section": "two-factor",
        "label": {
          "ko": "패스키",
          "en": "Passkey"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "passport",
    "cxf": [
      "passport"
    ],
    "icon": "globe",
    "name": {
      "ko": "여권",
      "en": "Passport"
    },
    "sections": [],
    "fields": [
      {
        "id": "number",
        "kind": "text",
        "fill": null,
        "cxf": "passport.passportNumber",
        "section": null,
        "label": {
          "ko": "여권 번호",
          "en": "Passport number"
        }
      },
      {
        "id": "name-latin",
        "kind": "text",
        "fill": null,
        "cxf": "passport.fullName",
        "section": null,
        "label": {
          "ko": "영문 이름",
          "en": "Name"
        }
      },
      {
        "id": "nationality",
        "kind": "text",
        "fill": null,
        "cxf": "passport.nationality",
        "section": null,
        "label": {
          "ko": "국적",
          "en": "Nationality"
        }
      },
      {
        "id": "issuing-country",
        "kind": "country",
        "fill": null,
        "cxf": "passport.issuingCountry",
        "section": null,
        "label": {
          "ko": "발행국",
          "en": "Issuing country"
        }
      },
      {
        "id": "birthday",
        "kind": "date",
        "fill": null,
        "cxf": "passport.birthDate",
        "section": null,
        "label": {
          "ko": "생년월일",
          "en": "Birthday"
        }
      },
      {
        "id": "sex",
        "kind": "text",
        "fill": null,
        "cxf": "passport.sex",
        "section": null,
        "label": {
          "ko": "성별",
          "en": "Sex"
        }
      },
      {
        "id": "issue-date",
        "kind": "date",
        "fill": null,
        "cxf": "passport.issueDate",
        "section": null,
        "label": {
          "ko": "발급일",
          "en": "Issued"
        }
      },
      {
        "id": "expiry-date",
        "kind": "date",
        "fill": null,
        "cxf": "passport.expiryDate",
        "section": null,
        "label": {
          "ko": "만료일",
          "en": "Expires"
        }
      },
      {
        "id": "issuer",
        "kind": "text",
        "fill": null,
        "cxf": "passport.issuingAuthority",
        "section": null,
        "label": {
          "ko": "발급 기관",
          "en": "Issued by"
        }
      },
      {
        "id": "photo",
        "kind": "file",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "사진",
          "en": "Photo"
        }
      }
    ]
  },
  {
    "id": "resident-card",
    "cxf": [
      "identity-document"
    ],
    "icon": "person.crop.rectangle",
    "name": {
      "ko": "주민등록증",
      "en": "Resident registration card"
    },
    "sections": [],
    "fields": [
      {
        "id": "name",
        "kind": "text",
        "fill": null,
        "cxf": "identity-document.fullName",
        "section": null,
        "label": {
          "ko": "이름",
          "en": "Name"
        }
      },
      {
        "id": "rrn-front",
        "kind": "text",
        "fill": "rrn-front",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "주민등록번호 앞자리",
          "en": "Number (first part)"
        }
      },
      {
        "id": "rrn-back",
        "kind": "concealed",
        "fill": "rrn-back",
        "cxf": null,
        "section": null,
        "label": {
          "ko": "주민등록번호 뒷자리",
          "en": "Number (second part)"
        }
      },
      {
        "id": "issue-date",
        "kind": "date",
        "fill": null,
        "cxf": "identity-document.issueDate",
        "section": null,
        "label": {
          "ko": "발급일",
          "en": "Issued"
        }
      },
      {
        "id": "issuer",
        "kind": "text",
        "fill": null,
        "cxf": "identity-document.issuingAuthority",
        "section": null,
        "label": {
          "ko": "발급 기관",
          "en": "Issued by"
        }
      },
      {
        "id": "photo",
        "kind": "file",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "사진",
          "en": "Photo"
        }
      }
    ]
  },
  {
    "id": "secure-note",
    "cxf": [
      "note"
    ],
    "icon": "note.text",
    "name": {
      "ko": "보안 메모",
      "en": "Secure note"
    },
    "sections": [],
    "fields": [
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Note"
        }
      }
    ]
  },
  {
    "id": "software-license",
    "cxf": [
      "custom-fields",
      "note"
    ],
    "icon": "app.badge",
    "name": {
      "ko": "소프트웨어 라이선스",
      "en": "Software license"
    },
    "sections": [],
    "fields": [
      {
        "id": "key",
        "kind": "concealed",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "라이선스 키",
          "en": "License key"
        }
      },
      {
        "id": "email",
        "kind": "email",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "등록 이메일",
          "en": "Registered email"
        }
      },
      {
        "id": "purchase-date",
        "kind": "date",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "구매일",
          "en": "Purchased"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "ssh-key",
    "cxf": [
      "ssh-key",
      "note"
    ],
    "icon": "key.horizontal",
    "name": {
      "ko": "SSH 키",
      "en": "SSH key"
    },
    "sections": [],
    "fields": [
      {
        "id": "private-key",
        "kind": "concealed-multiline",
        "fill": null,
        "cxf": "ssh-key.privateKey",
        "section": null,
        "label": {
          "ko": "개인키",
          "en": "Private key"
        }
      },
      {
        "id": "public-key",
        "kind": "multiline",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "공개키",
          "en": "Public key"
        }
      },
      {
        "id": "key-type",
        "kind": "text",
        "fill": null,
        "cxf": "ssh-key.keyType",
        "section": null,
        "label": {
          "ko": "종류",
          "en": "Key type"
        }
      },
      {
        "id": "fingerprint",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "지문",
          "en": "Fingerprint"
        }
      },
      {
        "id": "comment",
        "kind": "text",
        "fill": null,
        "cxf": "ssh-key.keyComment",
        "section": null,
        "label": {
          "ko": "설명",
          "en": "Comment"
        }
      },
      {
        "id": "allowed-hosts",
        "kind": "multiline",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "허용 호스트",
          "en": "Allowed hosts"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  },
  {
    "id": "wifi",
    "cxf": [
      "wifi",
      "note"
    ],
    "icon": "wifi",
    "name": {
      "ko": "Wi-Fi",
      "en": "Wi-Fi"
    },
    "sections": [],
    "fields": [
      {
        "id": "ssid",
        "kind": "text",
        "fill": null,
        "cxf": "wifi.ssid",
        "section": null,
        "label": {
          "ko": "SSID",
          "en": "SSID"
        }
      },
      {
        "id": "password",
        "kind": "concealed",
        "fill": null,
        "cxf": "wifi.passphrase",
        "section": null,
        "label": {
          "ko": "비밀번호",
          "en": "Password"
        }
      },
      {
        "id": "security",
        "kind": "choice",
        "fill": null,
        "cxf": "wifi.networkSecurityType",
        "section": null,
        "label": {
          "ko": "보안 방식",
          "en": "Security"
        }
      },
      {
        "id": "hidden",
        "kind": "boolean",
        "fill": null,
        "cxf": "wifi.hidden",
        "section": null,
        "label": {
          "ko": "숨겨진 네트워크",
          "en": "Hidden network"
        }
      },
      {
        "id": "place",
        "kind": "text",
        "fill": null,
        "cxf": null,
        "section": null,
        "label": {
          "ko": "장소",
          "en": "Place"
        }
      },
      {
        "id": "notes",
        "kind": "multiline",
        "fill": null,
        "cxf": "note.content",
        "section": null,
        "label": {
          "ko": "메모",
          "en": "Notes"
        }
      }
    ]
  }
] as const;

export type ItemTypeId = (typeof ITEM_TYPES)[number]["id"];

export const FILL_KINDS = [
  "address-line2",
  "bank-account",
  "bday",
  "cc-csc",
  "cc-exp",
  "cc-name",
  "cc-number",
  "current-password",
  "email",
  "family-name",
  "given-name",
  "new-password",
  "one-time-code",
  "postal-code",
  "rrn-back",
  "rrn-front",
  "street-address",
  "tel",
  "username"
] as const;

export type FillKind = (typeof FILL_KINDS)[number];
