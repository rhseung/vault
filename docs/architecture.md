# Vault 구조

> 어떻게 만드는지 정하는 문서다. 무엇을 만드는지는 [product.md](product.md), CLI·프로젝트 시크릿·에이전트는 [developer-secrets.md](developer-secrets.md).
> **(추측)** 은 공식 문서로 확인하지 못한 판단이다. 구현 첫 단계에서 하나씩 확인하고 지운다.

## 1. 핵심 결정

- **서버**: Vaultwarden 공식 Docker 이미지를 수정 없이 쓴다. 부족한 기능은 옆에 작은 사이드카로 채운다. 지켜야 할 계약은 Vaultwarden 코드가 아니라 Bitwarden 프로토콜이다.
- **코어**: 모든 클라이언트가 Rust 코어 `vault-core` 하나를 공유한다. 암호화, 프로토콜, 동기화, 데이터 모델을 한 곳에서만 구현해야 보안 버그도 한 번만 생긴다.
- **암호 기본 연산은 직접 구현하지 않는다**: AES, HMAC, HKDF, PBKDF2, Argon2, RSA, P-256은 검증된 RustCrypto 계열 라이브러리만 쓴다. 그 연산을 조합하는 프로토콜 층(키 계층, EncString, 동기화)만 직접 쓰고, Bitwarden `sdk-internal`과 공식 웹 금고를 정답지로 삼아 호환 테스트로 검증한다. `sdk-internal`은 링크하지 않는다(GPLv3 선택 시 우리도 GPLv3가 되므로).
- **새 아이템 타입은 서버에 추가하지 않는다**: 기존 Bitwarden 타입 + 암호화된 커스텀 필드 `vault.kind`로 구분한다.
- **라이선스**: MIT. GPL 코드를 링크하지 않고, Vaultwarden(AGPL-3.0)은 별도 서버로만 띄우므로 충돌이 없다. Bitwarden 클라이언트의 가져오기·자동완성 코드는 GPL 계열이라 읽고 참고만 하고 복사하지 않는다.
- **최소 OS**: iOS·iPadOS·macOS·watchOS 26. 본인 기기뿐이라 하위 호환이 필요 없고, 자격 증명 교환(CXP)과 Liquid Glass UI를 기본으로 쓴다.
- **설치**: Xcode 개발 서명으로 내 기기에 직접 설치한다. macOS 유니버설 자동완성 헬퍼와 데몬은 App Sandbox를 끈다. 공개 배포를 하게 되면 macOS는 App Store 밖(Developer ID + 공증, Sparkle 업데이트)이 자연스럽다.

## 2. 전체 구조

```mermaid
flowchart TB
  subgraph Devices["사용자 기기 (복호화는 여기서만)"]
    W[watchOS<br/>TOTP·즐겨찾기 보기]
    I[iOS·iPadOS<br/>자동완성 확장, 패스키·코드·텍스트]
    M[macOS<br/>Touch ID, vaultd, 유니버설 자동완성]
    B[브라우저 확장<br/>폼 감지·채우기, 웹 패스키]
    C[CLI·에이전트<br/>vault run, vault mcp]
    I -- WatchConnectivity --> W
    B -- 네이티브 메시징 --> M
    C -- 로컬 소켓 --> M
    Core["vault-core (Rust): 키 유도, 암호화, 동기화, 아이템 모델, TOTP, 패스키"]
    W & I & M & B & C --> Core
  end
  subgraph Server["서버 (암호문만 저장)"]
    VW["Vaultwarden (공식 Docker 이미지, 수정 없음)<br/>/identity · /api/sync · /notifications/hub"]
    SC["사이드카 (필요할 때)<br/>웹소켓 구독 후 APNs 무음 푸시"]
    VW --> SC
  end
  Core -- "HTTPS: 로그인, /api/sync, 웹소켓 알림" --> VW
```

다섯 클라이언트는 모두 `vault-core`를 거쳐서만 서버와 말한다. 브라우저 확장과 CLI는 macOS 앱에 붙어 잠금 해제를 빌리고, 워치는 아이폰에서 필요한 항목만 받는다. 서버는 내용을 풀 수 없다.

## 3. Vaultwarden과 Bitwarden 프로토콜

| 항목           | 내용                                                                                                                                 | 출처                                                                                                                |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------- |
| 라이선스·언어  | AGPL-3.0, Rust(Rocket). 1.37.5(2026-11-01) 기준, 클라이언트 2026.8.0 이상 요구                                                       | [GitHub](https://github.com/dani-garcia/vaultwarden), [릴리스](https://github.com/dani-garcia/vaultwarden/releases) |
| 지원 기능      | 개인·조직 금고, 폴더, 첨부파일, Send, 긴급 접근, TOTP 저장, FIDO2 WebAuthn 2단계 인증, OIDC SSO, 웹소켓 실시간 동기화, 아이콘 서비스 | [위키](https://github.com/dani-garcia/bitwarden_rs/wiki)                                                            |
| 없는 기능      | 패스키로 금고 로그인(검토 중), 공개 API 일부, 새 기기 로그인 보호, Secrets Manager(추측)                                             | [위키](https://github.com/dani-garcia/bitwarden_rs/wiki)                                                            |
| 비밀번호 → 키  | PBKDF2-SHA256 600,000회, 또는 Argon2id 기본값 6회·32 MiB·4스레드. 소금은 이메일                                                      | [KDF 문서](https://bitwarden.com/help/kdf-algorithms/)                                                              |
| 키 계층        | 마스터 키 → HKDF로 늘림 → 512비트 사용자 키(AES-256 + HMAC-SHA256)를 품. 아이템마다 64바이트 아이템 키가 따로 있음                   | [백서](https://bitwarden.com/help/bitwarden-security-white-paper/)                                                  |
| 공유           | 계정마다 RSA-2048 키쌍. 조직 키를 구성원의 공개키로 감싸 나눔                                                                        | [암호 구조](https://www.mintlify.com/bitwarden/clients/guide/cryptography)                                          |
| 암호문 형식    | `EncString` = 타입 번호, IV, 데이터, MAC을 이어 붙인 문자열(2번 = AES-CBC + HMAC). 새 형식 7번은 XChaCha20-Poly1305                  | [암호 구조](https://www.mintlify.com/bitwarden/clients/guide/cryptography)                                          |
| 서버가 보는 것 | 이메일, 기기 정보, 아이템 종류와 수정 시각. 이름·값·URL은 모두 암호문                                                                | [백서](https://bitwarden.com/help/bitwarden-security-white-paper/)                                                  |

로그인 흐름: 클라이언트가 마스터 키에서 한 번 더 해시한 값만 `/identity/connect/token`에 보내 토큰을 받는다. `/api/sync`로 금고 전체 암호문을 내려받아 로컬에서 푼다. 이후 변경은 웹소켓 알림(`/notifications/hub`)을 받고 바뀐 아이템만 다시 가져온다.

아이템 종류(`CipherType`)는 로그인, 보안 메모, 카드, 신원, SSH 키 다섯 가지다. 로그인 아이템은 TOTP 시드(`totp`)와 패스키 목록(`fido2Credentials`)을 함께 담는다. Bitwarden은 운전면허·여권·은행 계좌 타입을 개발 중이고(2026.5 웹 클라이언트에 코드가 보임, [커뮤니티](https://community.bitwarden.com/t/new-vault-item-types-passport-dl-bank-account-spotted-in-2026-5-0-has-anyone-seen-these-yet/97383)), Vaultwarden 1.37.4가 `pm-32009-new-item-types` 플래그를 추가했다.

## 4. 데이터 모델

모든 항목을 기존 Bitwarden 아이템 종류 안에 담고, 어떤 종류인지는 암호화된 커스텀 필드 `vault.kind`로 클라이언트끼리만 구분한다. Vaultwarden을 그대로 업데이트할 수 있고, 공식 Bitwarden 앱으로 열어도 데이터가 깨지지 않는다. 필드 종류, 섹션 구조, "채울 종류", 숨김 여부는 필드 메타데이터로 함께 저장한다. 사용자 경험상의 타입 목록은 [product.md 2.4](product.md#24-기본-타입-목록).

| 우리 항목                           | Bitwarden 타입                                      | 저장 방식                                                                                                                                                                    | 자동완성 대상              |
| ----------------------------------- | --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------- |
| 웹·앱 로그인                        | 로그인                                              | 아이디, 비밀번호, URI 목록(앱은 `app://<bundle id>`, (추측) Bitwarden 앱 URI 관례와 맞출지 확인)                                                                             | 웹, 앱, 맥 유니버설        |
| 2FA 코드                            | 로그인의 `totp`                                     | `otpauth://` URI. 코드는 기기에서 계산                                                                                                                                       | 인증 코드 칸, 확장, 워치   |
| 복구 코드                           | 로그인의 커스텀 필드 + 첨부파일                     | 코드 목록과 사용 여부, 원본 PDF·사진                                                                                                                                         | 복사                       |
| 패스키                              | 로그인의 `fido2Credentials`                         | credential_id, 알고리즘·곡선, PKCS#8 개인키, rp_id, user_handle, counter, discoverable ([bitwarden_fido](https://sdk-api-docs.bitwarden.com/src/bitwarden_fido/lib.rs.html)) | 시스템 패스키 제공자, 확장 |
| 신용·체크카드                       | 카드                                                | 번호, 유효기간, CVC                                                                                                                                                          | 결제 폼                    |
| 주민등록증                          | 신원 + `vault.kind=kr-id`                           | 주민번호는 신원의 SSN 칸, 발급일은 커스텀 필드                                                                                                                               | 본인 확인 폼, 텍스트 삽입  |
| 운전면허                            | 신원 + `vault.kind=driver-license`                  | 면허번호는 신원의 면허 칸, 종별·갱신일·암호일련번호는 커스텀 필드                                                                                                            | 같음                       |
| 여권                                | 신원 + `vault.kind=passport`                        | 여권번호는 신원의 여권 칸, 만료일은 커스텀 필드                                                                                                                              | 항공권·비자 폼             |
| 은행 계좌                           | 보안 메모 + `vault.kind=bank-account`               | 은행, 계좌번호, 예금주를 커스텀 필드로                                                                                                                                       | 송금·환불 폼, 텍스트 삽입  |
| API 토큰                            | 로그인 또는 보안 메모 + `vault.kind=api-credential` | 필드 이름이 곧 환경변수 후보                                                                                                                                                 | CLI, 셸 플러그인           |
| 환경 변수 묶음, DB, Wi-Fi, 라이선스 | 보안 메모 + `vault.kind=env                         | database                                                                                                                                                                     | wifi                       | license` | 커스텀 필드 | CLI, 접속 버튼 |
| SSH 키                              | SSH 키                                              | 개인키, 공개키, 지문                                                                                                                                                         | SSH 에이전트               |

Bitwarden의 운전면허·여권·계좌 타입이 정식 출시되고 Vaultwarden이 지원하면, `vault.kind` 항목을 공식 타입으로 옮기는 마이그레이션을 한 번 돌린다.

민감 필드는 커스텀 필드의 숨김 타입으로 저장하고, 보이거나 입력하기 전에 생체 인증을 다시 요구한다(Bitwarden reprompt 플래그).

사이트별 필드 매핑 규칙, 앱별 채우기 방법, 사이트 비밀번호 정책 같은 동기화가 필요한 설정도 암호화된 보안 메모 아이템(`vault.kind=settings`)에 담아 서버를 건드리지 않는다. (추측) 양이 커지면 별도 설계가 필요하다.

## 5. 클라이언트 구성

| 구성 요소                 | 하는 일                                                                                                                                  | 바인딩                           |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- |
| `vault-core`              | KDF, 키 계층, EncString, `/api/sync`, 로컬 암호화 캐시(SQLite), 아이템 스키마, CXF 변환, TOTP, 패스키 서명                               | 원본 Rust                        |
| `VaultKit` (Swift 패키지) | 코어를 Swift async API로 노출. Keychain, Secure Enclave, 생체 인증 연결                                                                  | UniFFI                           |
| macOS 앱                  | 금고 UI, 떠 있는 패널, 입력 팔레트, `vaultd` 데몬(확장·CLI가 붙는 로컬 IPC), SSH 에이전트, 유니버설 자동완성 헬퍼, 자격 증명 제공자 확장 | VaultKit                         |
| iOS·iPadOS 앱             | 금고 UI, 자격 증명 제공자 확장, 카메라 인식, 위젯                                                                                        | VaultKit                         |
| watchOS 앱                | TOTP와 즐겨찾기 읽기 전용                                                                                                                | 아이폰에서 받은 일부만 저장      |
| 브라우저 확장             | 폼 감지와 채우기, 웹 패스키 가로채기, 팝업                                                                                               | 코어를 WASM으로                  |
| CLI `vault`               | 시크릿 참조, `run`, MCP, 프록시, 플러그인                                                                                                | 코어 직접 링크, 값은 데몬에 요청 |

UI는 SwiftUI 하나로 macOS, iOS, iPadOS를 함께 짠다. 다른 곳은 레이아웃과 진입점(떠 있는 패널, 자동완성 시트)뿐이다. 공용 SwiftUI 디자인 시스템(별도 저장소, 이름 미정)을 의존성으로 쓴다.

**잠금 해제 키 보관**: 마스터 비밀번호로 푼 사용자 키를 Secure Enclave 키로 감싸 Keychain에 넣고, 접근 제어 `.biometryCurrentSet`을 건다. 이후 Face ID·Touch ID만으로 연다. 본 앱과 자동완성 확장은 App Group과 공유 키체인 그룹으로 같은 캐시와 키에 접근한다. 에이전트 grant용 키는 별도다([developer-secrets.md](developer-secrets.md#54-잠금-상태에서도-쓰는-방법)).

**브라우저 확장 연결**: 네이티브 메시징으로 macOS 앱과 대화해 확장에 마스터 비밀번호를 넣지 않고 Touch ID로 연다. Safari는 Safari Web Extension을 앱 번들에 넣고, Chrome과 Firefox도 같은 WebExtension 코드를 쓴다. Safari에서 패스키는 시스템 제공자가 처리하고, Chromium·Firefox에서는 확장이 페이지 스크립트로 `navigator.credentials.create/get`을 가로채고 서명은 `vault-core`가 한다(Bitwarden 확장과 같은 방식).

**동기화**: 데스크톱과 브라우저는 Vaultwarden 웹소켓으로 실시간 알림을 받는다. (추측) Vaultwarden 모바일 푸시는 Bitwarden 공식 푸시 릴레이를 거치므로 우리 앱(다른 번들 ID)에는 닿지 않는다. 그래서 iOS는 앱이 열릴 때와 백그라운드 새로 고침 때 동기화하고, 에이전트 승인을 위해 우리 APNs 키로 무음 푸시를 보내는 사이드카를 붙인다.

## 6. 서버 전략

| 선택지                            | 장점                                                               | 단점                                                                   |
| --------------------------------- | ------------------------------------------------------------------ | ---------------------------------------------------------------------- |
| **그대로 쓰기 + 사이드카 (채택)** | 보안 패치를 이미지 교체로 바로 받음. 공식 Bitwarden 앱도 계속 붙음 | 서버가 모르는 기능은 클라이언트나 사이드카에서 해결                    |
| 포크                              | 새 타입, 푸시를 서버에 직접 추가                                   | AGPL 포크 유지보수, 보안 패치 병합 부담(1.37.0~1.37.5가 2026년 7~11월) |
| 서버 새로 작성                    | 자유도 최대                                                        | 검증된 서버를 버리는 것이라 전제와 맞지 않음                           |

사이드카가 맡을 일: Vaultwarden 웹소켓을 구독해 우리 APNs 키로 "동기화하라"는 무음 푸시(내용 없음), 에이전트 승인 요청 푸시. 아이콘 프록시는 Vaultwarden에 이미 있어 만들지 않는다.

HTTPS와 정기 백업(SQLite 파일 + 첨부파일 폴더)은 필수다. 호스팅 위치(집 서버, VPS, Fly.io 등)는 미정이다.

## 7. Apple 플랫폼

### 7.1 Credential Provider Extension

시스템 자동완성에 끼어드는 유일한 공식 통로다. 비밀번호, 패스키, OTP, 임의 텍스트가 모두 이 확장으로 들어온다. 앱 본체는 금고 관리와 동기화, 확장은 시스템 요청 응답을 맡는다. 지원 플랫폼은 iOS, iPadOS, Mac Catalyst, macOS, visionOS이고 watchOS는 없다.

필수 구성([문서](https://developer.apple.com/documentation/authenticationservices/ascredentialproviderviewcontroller)):

1. Credential Provider Extension 타깃 추가, `ASCredentialProviderViewController` 상속.
2. 앱과 확장 양쪽에 `com.apple.developer.authentication-services.autofill-credential-provider` 엔타이틀먼트. (추측) 별도 신청 없이 Xcode Capabilities에서 켤 수 있다.
3. 앱과 확장이 같은 App Group을 공유해 암호화된 캐시를 함께 읽는다.
4. 확장 Info.plist의 `NSExtension > NSExtensionAttributes > ASCredentialProviderExtensionCapabilities`에 기능 플래그. 위치가 한 단계라도 틀리면 패스키 창에 앱이 안 뜬다([포럼](https://developer.apple.com/forums/thread/745587)).

| Capabilities 키                                                                | 의미                                | 도입                           |
| ------------------------------------------------------------------------------ | ----------------------------------- | ------------------------------ |
| `ProvidesPasswords`                                                            | 비밀번호                            | 기존                           |
| `ProvidesPasskeys`                                                             | 패스키 등록·사용                    | iOS 17 / macOS 14              |
| `ProvidesOneTimeCodes`                                                         | OTP                                 | iOS 18 / macOS 15              |
| `ProvidesTextToInsert`                                                         | 아무 텍스트 필드에 임의 텍스트 삽입 | iOS 18 (macOS 미지원으로 보임) |
| `SupportsCredentialExchange` + `SupportedCredentialExchangeVersions = ["1.0"]` | 다른 관리자와 가져오기·내보내기     | iOS·macOS 26                   |

진입점:

- `prepareCredentialList(for:requestParameters:)`: 사용자가 목록에서 앱을 눌렀을 때 비밀번호·패스키 선택 UI.
- `provideCredentialWithoutUserInteraction(for:)`: QuickType 제안을 탭했을 때 UI 없이 응답. 잠겨 있으면 `userInteractionRequired`로 거절하고 `prepareInterfaceToProvideCredential(for:)`로 넘어간다.
- `prepareInterface(forPasskeyRegistration:)`: 새 패스키 등록 UI.
- `prepareInterfaceForExtensionConfiguration()`: 설정에서 처음 켰을 때의 초기 화면.
- `prepareInterface(for: ASSavePasswordRequest)`, `performWithoutUserInteraction(generatePasswordsRequest:)`: 비밀번호 저장·생성 요청(도입 버전 문서 미표기).
- `report…` 메서드 4종: 아이디 변경, 패스키 폐기, 비밀번호 미사용 신호. `ASCredentialUpdater`의 신호로 금고를 최신으로 유지한다.

`ASCredentialIdentityStore`: 아이디와 사이트(비밀번호 제외)를 미리 등록해 두면 QuickType 바와 macOS 자동완성 팝업에 바로 뜬다. 메타데이터는 앱 컨테이너에 저장되고 앱을 지우면 함께 지워진다([Apple Platform Security](https://support.apple.com/guide/security/sec6319ac7b9/web)). 동기화마다 갱신한다.

### 7.2 기본 제공자 되기 (Apple 암호 대체)

별도 API가 아니라 사용자가 설정에서 우리 확장을 켜고 Apple 암호를 끄는 것이다.

- iOS·iPadOS: 설정 → 일반 → 자동 완성 및 암호([포럼](https://developer.apple.com/forums/thread/798048)). 여러 제공자를 동시에 켤 수 있고, 비밀번호와 OTP 제공자를 따로 고른다.
- macOS: (추측) 같은 '자동 완성 및 암호' 패널. 정확한 메뉴 이름은 실기기 확인.
- 앱 안에서 켜기 요청: `ASSettingsHelper.requestToTurnOnCredentialProviderExtension(completionHandler:)`. 결과는 Bool, 다시 부르려면 10초([문서](https://developer.apple.com/documentation/authenticationservices/assettingshelper)).
- 설정으로 보내기: `openCredentialProviderAppSettings`, `openVerificationCodeAppSettings`.
- 기관용 `pluginkit`으로 `com.apple.Passwords`를 끄는 사례가 있지만 일반 앱에선 쓰지 않는다([유타대](https://www.macos.utah.edu/silencing-apple-passwords-and-enabling-third-party-autofill/)).
- 확장은 Safari와 앱 안 로그인 화면에서 동작한다. (추측) Chrome 등은 시스템 제공자를 쓰지 않을 수 있어 자체 확장이 필요하다.

### 7.3 패스키

서드파티 제공자는 WebAuthn 인증기 역할을 직접 한다. OS는 clientData 해시까지만 만들고, 키 생성·서명·authenticatorData 구성은 우리 몫이다(세부 바이트 형식은 WebAuthn 명세로 확인).

- **등록**: 시스템이 `prepareInterface(forPasskeyRegistration:)` 호출. `ASPasskeyCredentialRequest`에 RP ID, 사용자 이름, userHandle, clientDataHash, 지원 알고리즘, 확장 입력(`prf`, `largeBlob`). `vault-core`가 키 쌍(ES256)을 만들고 attestation 객체를 구성해 `ASPasskeyRegistrationCredential`로 돌려준다. 개인키는 `fido2Credentials`에 암호화해 동기화하고 `ASPasskeyCredentialIdentity`를 등록한다.
- **사용**: 저장된 개인키로 authenticatorData + clientDataHash에 서명해 `ASPasskeyAssertionCredential`로 돌려준다. 동기화 패스키의 counter는 0이 일반적이다(추측, Bitwarden은 counter를 저장함).
- **조건부 등록**(iOS 18 / macOS 15): 비밀번호 로그인 직후 `requestStyle: .conditional` 요청이 오면 `performWithoutUserInteractionIfPossible(passkeyRegistration:)`로 묻지 않고 만든다. 방금 우리가 비밀번호를 채운 경우에만 허용된다.
- **PRF·largeBlob**: `ASPasskeyCredentialExtensionInput`/`Output`.
- **AAGUID**: 우리만의 AAGUID를 정하고 FIDO 커뮤니티 목록 등록을 고려한다(필수 아님).

### 7.4 OTP와 텍스트 삽입

OTP([문서](https://developer.apple.com/documentation/authenticationservices/providing-one-time-passcodes-to-autofill)): `ProvidesOneTimeCodes`. `.oneTimeCode` 요청에 `completeOneTimeCodeRequest(using:)`로 같은 도메인 로그인의 `totp` 코드를 돌려준다. 목록은 `prepareOneTimeCodeCredentialList(for:)`. 일부 사이트에서 서비스 식별자가 비거나 분기가 호출되지 않는다는 보고가 있다([포럼 1](https://developer.apple.com/forums/thread/771948), [포럼 2](https://developer.apple.com/forums/thread/782865)).

텍스트 삽입: `ProvidesTextToInsert`, `prepareInterfaceForUserChoosingTextToInsert()`, `completeRequest(withTextToInsert:)`. 필드를 자동 인식하는 기능이 아니라 사용자가 항목과 필드를 고르는 방식이다. macOS에서는 동작하지 않는다는 질문에 Apple이 피드백만 요청했다([포럼](https://developer.apple.com/forums/thread/769017)), 간헐적 실패 보고도 있다([포럼](https://developer.apple.com/forums/thread/776124)). 그래서 macOS의 신분증·계좌·토큰은 유니버설 자동완성 헬퍼와 브라우저 확장이 맡는다. 시스템 API에는 카드·주소·신원을 형식 있게 넘기는 경로가 없어(추측) 웹폼은 브라우저 확장이 칸별로 채운다.

### 7.5 자격 증명 교환 (CXP)

FIDO Alliance 표준이다. CXP는 전송 절차, CXF는 데이터 형식이고 Apple, Google, Microsoft, 1Password, Bitwarden, Dashlane이 함께 만들었다. CXF v1.0은 2025-08 Proposed Standard, 2026-03 정오표([CXF v1.0](https://fidoalliance.org/specs/cx/cxf-v1.0-ps-20250814.html)).

CXF 항목 유형 17개: `basic-auth`, `passkey`, `totp`, `note`, `credit-card`, `address`, `person-name`, `drivers-license`, `passport`, `identity-document`, `api-key`, `ssh-key`, `wifi`, `file`, `custom-fields`, `generated-password`, `item-reference`. Vault의 항목 모델을 이 유형에 맞춰 변환을 단순하게 한다.

Apple 플랫폼 동작([Export](https://developer.apple.com/documentation/authenticationservices/ascredentialexportmanager), [Import](https://developer.apple.com/documentation/authenticationservices/ascredentialimportmanager)):

1. 내보내는 앱이 `requestExport(for:)`를 부르면 시스템 UI가 받을 앱을 고르게 한다.
2. `ExportOptions`로 형식 버전이 오고, 내보내는 앱은 `ASExportedCredentialData`를 만들어 `exportCredentials(_:)`에 넘긴다.
3. 시스템이 받는 앱을 `ASCredentialExchangeActivity`로 실행한다. 받는 앱은 `userInfo`의 토큰으로 `importCredentials(token:)`.
4. 파일은 디스크에 쓰이지 않고 두 앱의 신원은 OS가 확인한다.

구현: 확장 Info.plist에 `SupportsCredentialExchange`, `SupportedCredentialExchangeVersions = ["1.0"]`, 앱 Info.plist `NSUserActivityTypes`에 `ASCredentialExchangeActivityType`. 받은 데이터를 미리보기, 중복 처리 후 클라이언트에서 암호화해 Vaultwarden에 올린다. iOS 26 초기에는 Apple 암호의 내보내기 목록에 서드파티 앱이 안 뜨는 버그가 있었고 26.4에서 고쳐졌다고 한다([포럼](https://developer.apple.com/forums/thread/819382)). Bitwarden이 iOS 26에서 구현해 참고할 수 있다([보도자료](https://www.businesswire.com/news/home/20250915119188/en)). Apple이 밝힌 CXP 범위는 비밀번호, 패스키, 인증 코드이고 Wi-Fi는 언급이 없다([9to5Mac](https://9to5mac.com/2025/06/13/ios-26-passkeys-password-transfer/)). macOS 26 암호 앱의 CXP 내보내기 여부는 확인하지 못했다.

출처별 경로:

| 출처                  | 권장 경로                                           | 패스키               | 그 밖                                                            |
| --------------------- | --------------------------------------------------- | -------------------- | ---------------------------------------------------------------- |
| Apple 암호            | iPhone 암호 앱 ⋯ → 다른 앱으로 데이터 내보내기(CXP) | 옮겨짐               | Mac 암호 앱 파일 → 모든 암호를 파일로 내보내기(CSV)              |
| 1Password             | iOS 앱 설정 → 고급 → 내보내기 시작(CXP)             | 옮겨짐(모바일에서만) | 데스크톱 1PUX(압축 안의 JSON). 데스크톱 내보내기에는 패스키 없음 |
| Bitwarden·Vaultwarden | 같은 서버면 그대로                                  | 그대로               | 다른 서버는 JSON 또는 CXP                                        |
| Dashlane 등           | CXP(지원 시)                                        | 옮겨짐               | CSV                                                              |
| 브라우저              | CSV                                                 | 안 옮겨짐            |                                                                  |

### 7.6 Wi-Fi

| 플랫폼     | 저장된 항목으로 연결                                                                                                                               | 기기의 Wi-Fi 암호 읽기                                          |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| iOS·iPadOS | `NEHotspotConfigurationManager.apply`, 사용자 승인 창, Hotspot Configuration 엔타이틀먼트                                                          | 불가([포럼](https://developer.apple.com/forums/thread/692709))  |
| watchOS    | 같은 API(watchOS 7부터)                                                                                                                            | 불가                                                            |
| macOS      | CoreWLAN `CWInterface.associate`. 암호가 시스템 키체인에 영구 저장되고 앱이 지울 수 없음([포럼](https://developer.apple.com/forums/thread/805392)) | `CWKeychainFindWiFiPassword`, 관리자 암호 입력창을 피할 수 없음 |

- 우리가 추가한 네트워크는 Vault를 지우면 함께 사라지므로 "한 번만 연결"을 기본으로 둔다.
- `getConfiguredSSIDs`는 Vault가 추가한 네트워크만 돌려준다.
- 금고 안에만 있는 항목은 누르기 전까지 자동 연결되지 않는다.
- Mac 일괄 가져오기: iCloud 키체인으로 iPhone의 Wi-Fi도 Mac에 있다. 알려진 네트워크 목록에서 고른 것만 읽는다. (추측) 네트워크마다 관리자 암호를 물을 가능성이 크다. 목록 API와 위치 권한 필요 여부는 구현 때 확인.
- iPhone: Apple 암호 앱의 '네트워크 QR 코드 보기'를 스캔([MacRumors](https://www.macrumors.com/how-to/share-wi-fi-passwords-with-qr-code-ios)). 같은 형식의 QR을 Vault가 만들어 공유한다.

### 7.7 macOS 유니버설 자동완성의 플랫폼 조건

| 계층              | 동작 범위                                            | 필요한 것                       |
| ----------------- | ---------------------------------------------------- | ------------------------------- |
| 시스템 자동완성   | Safari, content type을 지정한 네이티브 앱, 패스키 창 | 7.1 확장 + 사용자 설정          |
| 유니버설 자동완성 | 모든 앱, 관리자 암호 창, 터미널 `sudo`               | 전역 단축키 + 다른 앱 제어 권한 |

macOS 27.3([9to5Mac](https://9to5mac.com/2026/11/16/macos-27-3-includes-new-privacy-controls-for-full-disk-access-and-more/))은 통합 권한을 '손쉬운 사용'(보조 기술 전용, 엔타이틀먼트 심사)과 'System and App Protection Override'(다른 앱 제어)로 나눈다. 사용자는 제어할 앱을 골라 허용하고, 제어 중일 때 메뉴 막대에 표시가 뜬다. 2026-12-17 기준 RC 단계다. 다른 앱의 필드를 읽고 쓰는 헬퍼는 App Sandbox를 끈다. 필드 탐지는 AX 트리의 역할·속성으로, 입력은 값 설정·키 입력·붙여넣기로 한다([product.md 4.2](product.md#42-맥-유니버설-자동완성-단축키)). 1Password의 동작은 [지원 문서](https://support.1password.com/mac-universal-autofill/) 참고.

### 7.8 watchOS

Credential Provider가 없고, `ASAuthorizationPlatformPublicKeyCredentialProvider`도 watchOS를 지원하지 않는다([문서](https://developer.apple.com/documentation/authenticationservices/asauthorizationplatformpublickeycredentialprovider)). 워치 로그인 칸은 iPhone의 Continuity Keyboard가 처리하는데, iPhone에 켠 서드파티 제공자가 제안되는지는 문서에 없다(추측: 실기기 확인, [문서](https://developer.apple.com/documentation/watchos-apps/authenticating-users-on-apple-watch)). 워치 앱은 TOTP 계산, 즐겨찾기 보기, Wi-Fi 접속, 승인만 한다.

### 7.9 OS 변경 이력

| 시점    | OS                | 변경                                                                                                                                                             | 의미                                        |
| ------- | ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| 2026-11 | macOS 27.3        | 다른 앱 제어 권한 분리                                                                                                                                           | 유니버설 자동완성 권한 안내를 27.3 기준으로 |
| 2026-06 | iOS·macOS 27      | Apple 암호 앱이 약한 비밀번호를 AI로 자동 변경([9to5Mac](https://9to5mac.com/2026/06/08/ios-27s-passwords-app-can-change-your-passwords-for-you-automatically/)) | 서드파티 API 없음. 경쟁 기능으로만 참고     |
| 2026-06 | iOS·macOS 27      | 제공자 API 신규 변경                                                                                                                                             | 확인 못 함(추측: 큰 변화 없음)              |
| 2025-09 | iOS·macOS 26      | CXP Import/Export Manager, Signal API, Account Creation API([Corbado](https://www.corbado.com/blog/wwdc25-passkeys-os26))                                        | 이전 경로, 금고 최신 유지                   |
| 2024-09 | iOS 18 / macOS 15 | OTP, 텍스트 삽입, 조건부 패스키, PRF·largeBlob, 앱 내 켜기 요청                                                                                                  |                                             |
| 2023-09 | iOS 17 / macOS 14 | 서드파티 패스키 제공자, `ASSettingsHelper`                                                                                                                       |                                             |

## 8. 위험과 확인할 추측

일정을 가장 크게 흔들 위험은 `vault-core`의 프로토콜 호환 테스트와 문서가 얇은 CXP다. 둘 다 일찍 손대서 막히는 지점을 먼저 확인한다.

확인할 추측: 워치 자동완성 API 부재, 시스템 자동완성에 의미 기반 필드가 없음, macOS 텍스트 삽입 미지원, Vaultwarden 푸시가 우리 앱에 닿지 않음, 앱 URI 관례, Vaultwarden의 Secrets Manager 미지원, Chrome에서 시스템 패스키 제공자 동작, Mac Wi-Fi 일괄 가져오기의 관리자 암호 횟수.

## 출처

2026-12-17 열람.

- Vaultwarden: [GitHub](https://github.com/dani-garcia/vaultwarden), [위키](https://github.com/dani-garcia/bitwarden_rs/wiki), [패스키 토론](https://github.com/dani-garcia/vaultwarden/discussions/3355)
- Bitwarden: [보안 백서](https://bitwarden.com/help/bitwarden-security-white-paper/), [KDF](https://bitwarden.com/help/kdf-algorithms/), [클라이언트 암호 구조](https://www.mintlify.com/bitwarden/clients/guide/cryptography), [sdk-internal 라이선스](https://next.ink/brief_article/bitwarden-passe-son-sdk-sous-gplv3-pour-en-finir-avec-les-interrogations-sur-sa-licence), [CXP 블로그](https://bitwarden.com/blog/security-vendors-join-forces-to-make-passkeys-more-portable-for-everyone/), [1Password에서 가져오기](https://bitwarden.com/help/import-from-1password/)
- Apple: [AuthenticationServices updates](https://developer.apple.com/documentation/updates/authenticationservices), [WWDC25 세션 279](https://developer.apple.com/videos/play/wwdc2025/279/), [NEHotspotConfigurationManager](https://developer.apple.com/documentation/networkextension/nehotspotconfigurationmanager)
- 1Password: [Universal Autofill](https://support.1password.com/mac-universal-autofill/), [2026년 5월 공지](https://www.1password.community/announcements-52/may-2026-at-1password-native-macos-autofill-a-new-developer-site-and-more-24666)
