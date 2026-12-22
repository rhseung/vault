// cargo xtask gen이 vault-core 레지스트리에서 만든다. 손으로 고치지 않는다.

export const OPS = [
  {
    "access": "write",
    "id": "autofill.forget",
    "kind": "action",
    "summary": "Forget learned boxes on a site"
  },
  {
    "access": "write",
    "id": "autofill.ignore",
    "kind": "action",
    "summary": "Never fill a box on a site"
  },
  {
    "access": "reveal",
    "id": "autofill.item-copy",
    "kind": "query",
    "summary": "Hand the browser popup one field's value to copy, after Touch ID"
  },
  {
    "access": "write",
    "id": "autofill.learn",
    "kind": "action",
    "summary": "Remember which field fills a box on a site"
  },
  {
    "access": "write",
    "id": "autofill.never-save",
    "kind": "action",
    "summary": "Stop or resume offering to save logins on a site"
  },
  {
    "access": "write",
    "id": "autofill.passkey-create",
    "kind": "action",
    "summary": "Make a passkey for a site after the person confirms"
  },
  {
    "access": "write",
    "id": "autofill.passkey-get",
    "kind": "action",
    "summary": "Sign in to a site with a passkey after the person confirms"
  },
  {
    "access": "write",
    "id": "autofill.passkey-signal",
    "kind": "action",
    "summary": "Apply a site's report that a passkey was removed or its user renamed"
  },
  {
    "access": "read",
    "id": "autofill.preferences",
    "kind": "query",
    "summary": "Read the autofill settings shared by every device"
  },
  {
    "access": "read",
    "id": "autofill.provider-identities",
    "kind": "query",
    "summary": "List the user names, passkeys and code labels the system autofill shows"
  },
  {
    "access": "reveal",
    "id": "autofill.provider-password",
    "kind": "query",
    "summary": "Give the system autofill a login's user name and password"
  },
  {
    "access": "reveal",
    "id": "autofill.provider-text",
    "kind": "query",
    "summary": "Give the system one field's value to insert as text"
  },
  {
    "access": "read",
    "id": "autofill.provider-texts",
    "kind": "query",
    "summary": "List the fields the system can insert as plain text"
  },
  {
    "access": "read",
    "id": "autofill.rules",
    "kind": "query",
    "summary": "List learned boxes, optionally for one site"
  },
  {
    "access": "write",
    "id": "autofill.save-login",
    "kind": "action",
    "summary": "Save the user name and password a page was signed in with"
  },
  {
    "access": "reveal",
    "id": "autofill.save-offer",
    "kind": "query",
    "summary": "Decide whether to offer saving what a page was signed in with"
  },
  {
    "access": "write",
    "id": "autofill.set-preferences",
    "kind": "action",
    "summary": "Change the autofill settings shared by every device"
  },
  {
    "access": "read",
    "id": "autofill.site-accounts",
    "kind": "query",
    "summary": "List the accounts saved for a page, without values"
  },
  {
    "access": "reveal",
    "id": "autofill.site-fill",
    "kind": "query",
    "summary": "Hand a page the login or one-time code it was saved for, after Touch ID"
  },
  {
    "access": "read",
    "id": "autofill.universal-apps",
    "kind": "query",
    "summary": "List apps with remembered items and fill methods"
  },
  {
    "access": "write",
    "id": "autofill.universal-forget",
    "kind": "action",
    "summary": "Forget the items and fill method remembered for an app"
  },
  {
    "access": "read",
    "id": "autofill.universal-permission",
    "kind": "query",
    "summary": "Name the macOS privacy setting the autofill helper needs"
  },
  {
    "access": "read",
    "id": "autofill.universal-plan",
    "kind": "query",
    "summary": "Decide what to fill in the focused box of a Mac app and how"
  },
  {
    "access": "write",
    "id": "autofill.universal-result",
    "kind": "action",
    "summary": "Remember how a fill went in an app"
  },
  {
    "access": "reveal",
    "id": "autofill.universal-values",
    "kind": "query",
    "summary": "Give the Mac autofill helper the values to type"
  },
  {
    "access": "write",
    "id": "import.apply",
    "kind": "action",
    "summary": "Import items, merging or skipping duplicates"
  },
  {
    "access": "reveal",
    "id": "export.csv",
    "kind": "query",
    "summary": "Export logins as a plaintext CSV for other password managers"
  },
  {
    "access": "read",
    "id": "import.preview",
    "kind": "query",
    "summary": "Count what an import would bring in and find duplicates, without values"
  },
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
    "id": "item.adopt",
    "kind": "action",
    "summary": "Take in an item moved from another vault"
  },
  {
    "access": "write",
    "id": "item.archive",
    "kind": "action",
    "summary": "Archive an item, or take it out of the archive"
  },
  {
    "access": "write",
    "id": "item.create",
    "kind": "action",
    "summary": "Create an item"
  },
  {
    "access": "write",
    "id": "item.db-from-url",
    "kind": "action",
    "summary": "Fill a database item from a connection URL"
  },
  {
    "access": "reveal",
    "id": "item.db-url",
    "kind": "query",
    "summary": "Build the connection URL of a database item"
  },
  {
    "access": "write",
    "id": "item.duplicate",
    "kind": "action",
    "summary": "Copy an item into a new one"
  },
  {
    "access": "write",
    "id": "item.edit",
    "kind": "action",
    "summary": "Change an item's title, tags, favorite, icon, icon color and field values"
  },
  {
    "access": "write",
    "id": "item.edit-field",
    "kind": "action",
    "summary": "Change a field's value, label, kind, fill kind or protection"
  },
  {
    "access": "write",
    "id": "item.edit-section",
    "kind": "action",
    "summary": "Rename a section"
  },
  {
    "access": "destroy",
    "id": "item.empty-trash",
    "kind": "action",
    "summary": "Delete the items in the trash for good"
  },
  {
    "access": "read",
    "id": "item.env-diff",
    "kind": "query",
    "summary": "Compare two profiles of an environment variable bundle by name, without values"
  },
  {
    "access": "write",
    "id": "item.env-paste",
    "kind": "action",
    "summary": "Paste a .env file into an environment variable bundle"
  },
  {
    "access": "write",
    "id": "item.env-set",
    "kind": "action",
    "summary": "Set one variable in an environment variable bundle"
  },
  {
    "access": "destroy",
    "id": "item.env-unset",
    "kind": "action",
    "summary": "Remove a variable, or one profile's value, from an environment variable bundle"
  },
  {
    "access": "reveal",
    "id": "item.export",
    "kind": "query",
    "summary": "Hand over a whole item, history included, to move it to another vault"
  },
  {
    "access": "read",
    "id": "item.get",
    "kind": "query",
    "summary": "Show an item without its concealed values"
  },
  {
    "access": "read",
    "id": "item.health",
    "kind": "query",
    "summary": "Find weak, reused and breached passwords, missing 2FA, low recovery codes and expiring items"
  },
  {
    "access": "reveal",
    "id": "item.history",
    "kind": "query",
    "summary": "Show the earlier values of a password or other concealed field"
  },
  {
    "access": "write",
    "id": "item.history-restore",
    "kind": "action",
    "summary": "Put an earlier value of a field back"
  },
  {
    "access": "read",
    "id": "item.icon-choices",
    "kind": "query",
    "summary": "List the websites and apps an item's icon can come from"
  },
  {
    "access": "read",
    "id": "item.list",
    "kind": "query",
    "summary": "List items by type or text, without values"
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
    "access": "reveal",
    "id": "item.otp-code",
    "kind": "query",
    "summary": "Show a login's current one-time code"
  },
  {
    "access": "read",
    "id": "item.otp-match",
    "kind": "query",
    "summary": "Suggest which login a scanned 2FA QR code belongs to"
  },
  {
    "access": "write",
    "id": "item.otp-set",
    "kind": "action",
    "summary": "Add a one-time code from a QR code or otpauth link to a login"
  },
  {
    "access": "destroy",
    "id": "item.purge",
    "kind": "action",
    "summary": "Delete an item for good on every device"
  },
  {
    "access": "write",
    "id": "item.recovery-code-use",
    "kind": "action",
    "summary": "Mark a 2FA recovery code as used"
  },
  {
    "access": "write",
    "id": "item.recovery-codes-set",
    "kind": "action",
    "summary": "Save a site's 2FA recovery codes from pasted or recognized text"
  },
  {
    "access": "read",
    "id": "item.reminders",
    "kind": "query",
    "summary": "List expiry dates and reminder dates to notify about"
  },
  {
    "access": "destroy",
    "id": "item.remove-field",
    "kind": "action",
    "summary": "Remove a field from an item"
  },
  {
    "access": "destroy",
    "id": "item.remove-section",
    "kind": "action",
    "summary": "Remove a section and the fields in it"
  },
  {
    "access": "write",
    "id": "item.restore",
    "kind": "action",
    "summary": "Take an item back out of the trash"
  },
  {
    "access": "reveal",
    "id": "item.reveal",
    "kind": "query",
    "summary": "Show an item's concealed values"
  },
  {
    "access": "read",
    "id": "item.scan-text",
    "kind": "query",
    "summary": "Split text recognized in a card or ID photo into item fields"
  },
  {
    "access": "write",
    "id": "item.ssh-generate",
    "kind": "action",
    "summary": "Make a new Ed25519 SSH key and save it as an SSH key item"
  },
  {
    "access": "write",
    "id": "item.ssh-import",
    "kind": "action",
    "summary": "Save an SSH private key as an SSH key item"
  },
  {
    "access": "write",
    "id": "item.trash",
    "kind": "action",
    "summary": "Move an item to the trash"
  },
  {
    "access": "write",
    "id": "item.wifi-import",
    "kind": "action",
    "summary": "Save Wi-Fi networks from the Mac's keychain or scanned QR codes"
  },
  {
    "access": "reveal",
    "id": "item.wifi-qr",
    "kind": "query",
    "summary": "Make the join QR code for a Wi-Fi item"
  },
  {
    "access": "reveal",
    "id": "ref.read",
    "kind": "query",
    "summary": "Read the value a vault:// reference points to"
  },
  {
    "access": "destroy",
    "id": "ref.write",
    "kind": "action",
    "summary": "Replace the value a vault:// reference points to"
  },
  {
    "access": "read",
    "id": "device.list",
    "kind": "query",
    "summary": "List the devices that share this vault"
  },
  {
    "access": "write",
    "id": "device.register",
    "kind": "action",
    "summary": "Add this device to the device list"
  },
  {
    "access": "destroy",
    "id": "device.remove",
    "kind": "action",
    "summary": "Remove a device from the device list"
  },
  {
    "access": "write",
    "id": "device.rename",
    "kind": "action",
    "summary": "Rename a device"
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
        "fill": "bank",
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
        "fill": "account-holder",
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
        "fill": "name",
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
        "fill": "bday",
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
        "fill": "license-number",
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
        "fill": "license-serial",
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
        "fill": "id-issue-date",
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
        "fill": "id-expiry",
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
    "sections": [],
    "fields": [
      {
        "id": "name",
        "kind": "name",
        "fill": "name",
        "cxf": "person-name",
        "section": null,
        "label": {
          "ko": "이름",
          "en": "Name"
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
        "id": "address",
        "kind": "address",
        "fill": "street-address",
        "cxf": "address",
        "section": null,
        "label": {
          "ko": "주소",
          "en": "Address"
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
        "fill": "passport-number",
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
        "fill": "name-latin",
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
        "fill": "nationality",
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
        "fill": "bday",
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
        "fill": "sex",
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
        "fill": "id-issue-date",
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
        "fill": "id-expiry",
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
        "fill": "name",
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
        "fill": "id-issue-date",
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
  "account-holder",
  "address-level1",
  "address-level2",
  "address-line1",
  "address-line2",
  "bank",
  "bank-account",
  "bday",
  "cc-csc",
  "cc-exp",
  "cc-name",
  "cc-number",
  "country",
  "current-password",
  "email",
  "employee-id",
  "family-name",
  "given-name",
  "id-expiry",
  "id-issue-date",
  "license-number",
  "license-serial",
  "military-id",
  "name",
  "name-latin",
  "nationality",
  "new-password",
  "one-time-code",
  "passport-number",
  "postal-code",
  "rrn-back",
  "rrn-front",
  "sex",
  "street-address",
  "student-id",
  "tel",
  "username"
] as const;

export type FillKind = (typeof FILL_KINDS)[number];
