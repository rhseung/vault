# Vault 구조

> 어떻게 만드는지 정하는 문서다. 무엇을 만드는지는 [product.md](product.md), CLI·프로젝트 시크릿·에이전트는 [developer-secrets.md](developer-secrets.md).
> **(추측)** 은 공식 문서로 확인하지 못한 판단이다. 구현 첫 단계에서 하나씩 확인하고 지운다.

## 1. 핵심 결정

- **동기화**: CloudKit 개인 데이터베이스를 쓴다. 자체 서버는 없다. Apple은 암호문만 보관하고, 암호화와 복호화는 기기에서만 한다. CloudKit의 `encryptedValues`에 기대지 않고 우리가 암호화한 바이트를 일반 필드에 넣는다(3.5).
- **잠금 해제**: 마스터 비밀번호가 없다. 평소에는 기기의 Face ID, Touch ID, 기기 암호로 연다. 새 기기에는 iCloud 키체인이 루트 키를 옮겨 주고, 최후 수단으로 인쇄용 복구 키트를 둔다(4절).
- **코어**: 모든 클라이언트가 Rust 코어 `vault-core` 하나를 공유한다. 암호화, 레코드 형식, 병합, 아이템 모델을 한 곳에서만 구현해야 보안 버그도 한 번만 생긴다.
- **암호 기본 연산은 직접 구현하지 않는다**: XChaCha20-Poly1305, HKDF, HPKE(X25519), Ed25519, Argon2 같은 연산은 검증된 RustCrypto 계열 라이브러리만 쓴다. 그 연산을 조합하는 키 계층과 레코드 형식은 직접 쓰되, 새로 발명하지 않고 1Password 보안 백서와 Bitwarden 설계를 근거로 삼는다(3절).
- **데이터 모델**: 우리 스키마를 쓰고, 항목 유형은 FIDO CXF에 맞춘다. 다른 관리자와의 가져오기·내보내기가 변환 없이 가깝게 맞는다.
- **브라우저 확장은 맥 앱을 거친다**: 확장 혼자서는 금고를 열지 않는다. 키와 복호화는 맥 앱에만 있고, 확장은 네이티브 메시징으로 요청한다. 앱이 없으면 확장이 설치를 안내한다.
- **CI와 팀 공유**: CloudKit에 닿지 않는 곳(CI, 다른 사람의 Linux)은 `vault.toml`의 age `sealed` 값으로 처리한다([developer-secrets.md](developer-secrets.md)).
- **라이선스**: MIT. Bitwarden `sdk-internal`·클라이언트를 비롯한 GPL 코드는 링크하지도 복사하지도 않고 읽기만 한다.
- **최소 OS**: iOS·iPadOS·macOS·watchOS 26. 본인 기기뿐이라 하위 호환이 필요 없고, 자격 증명 교환(CXP)과 Liquid Glass UI를 기본으로 쓴다.
- **설치와 업데이트**: main에 머지되면 CI가 배포한다. iOS·iPadOS·watchOS는 TestFlight 내부 테스트로, macOS는 Developer ID로 서명하고 공증해 GitHub Releases에 올리고 Sparkle이 업데이트한다. macOS 유니버설 자동완성 헬퍼와 데몬이 App Sandbox를 끄므로 맥 앱은 App Store와 TestFlight에 올릴 수 없다. 배포 빌드는 CloudKit 운영 환경을, 디버그 빌드는 개발 환경을 쓴다. 자세한 것은 [release.md](release.md).

## 2. 전체 구조

```mermaid
flowchart TB
  subgraph Devices["사용자 기기 (복호화는 여기서만)"]
    W[watchOS<br/>TOTP, 즐겨찾기, 승인]
    I[iOS·iPadOS<br/>자동완성 확장, 패스키·코드·텍스트]
    M[macOS 앱 + vaultd<br/>Touch ID, 유니버설 자동완성]
    B[브라우저 확장<br/>폼 감지·채우기, 웹 패스키]
    C[CLI·에이전트<br/>vault run, vault mcp]
    I -- WatchConnectivity --> W
    B -- 네이티브 메시징 --> M
    C -- 로컬 소켓 --> M
    Core["vault-core (Rust): 키 계층, 암호화, 병합, 아이템 모델, TOTP, 패스키"]
    I & M --> Core
  end
  subgraph Apple["Apple (암호문만 저장)"]
    CK["CloudKit 개인 DB<br/>금고마다 커스텀 존"]
    KC["iCloud 키체인<br/>루트 키 (종단 암호화)"]
  end
  I & M -- "CKSyncEngine, 무음 푸시" --> CK
  I & M -- "동기화 키체인 항목" --> KC
```

| 구성 요소                 | 하는 일                                                                                                                                  | 바인딩                       |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------- |
| `vault-core`              | 키 계층, 레코드 암호화·복호화, 필드 단위 병합, 로컬 암호화 캐시(SQLite), 아이템 스키마, CXF 변환, TOTP, 패스키 서명, 폼 분류 규칙        | 원본 Rust                    |
| `VaultKit` (Swift 패키지) | 코어를 Swift async API로 노출. CKSyncEngine, 키체인, Secure Enclave, 생체 인증 연결                                                      | UniFFI                       |
| macOS 앱                  | 금고 UI, 떠 있는 패널, 입력 팔레트, `vaultd` 데몬(확장·CLI가 붙는 로컬 IPC), SSH 에이전트, 유니버설 자동완성 헬퍼, 자격 증명 제공자 확장 | VaultKit                     |
| iOS·iPadOS 앱             | 금고 UI, 자격 증명 제공자 확장, 카메라 인식, 위젯, 승인                                                                                  | VaultKit                     |
| watchOS 앱                | TOTP, 즐겨찾기 보기, Wi-Fi 접속, 승인                                                                                                    | 아이폰에서 받은 일부만 저장  |
| 브라우저 확장             | 폼 감지와 채우기, 웹 패스키 가로채기, 떠 있는 패널. 값과 서명은 맥 앱에 요청                                                             | 폼 분류 규칙만 WASM으로 공유 |
| CLI `vault`               | 시크릿 참조, `run`, MCP, 프록시, 플러그인. 값은 `vaultd`에 요청                                                                          | 코어 직접 링크               |

UI는 SwiftUI 하나로 macOS, iOS, iPadOS를 함께 짠다. 다른 곳은 레이아웃과 진입점(떠 있는 패널, 자동완성 시트)뿐이다. 공용 SwiftUI 디자인 시스템(별도 저장소, 이름 미정)을 의존성으로 쓴다.

**브라우저 확장 연결**: Safari는 Safari Web Extension을 앱 번들에 넣고, Chrome·Arc·Firefox도 같은 WebExtension 코드를 쓴다. 확장은 네이티브 메시징으로 맥 앱과 대화하고, 앱이 Touch ID로 확인한 뒤 필요한 값 하나만 돌려준다. Safari에서 패스키는 시스템 제공자가 처리하고, Chromium·Firefox에서는 확장이 페이지 스크립트로 `navigator.credentials.create/get`을 가로채 맥 앱에 서명을 맡긴다. 앱이 없거나 응답하지 않으면 확장은 설치 안내만 보인다.

- Chromium 계열과 Firefox는 네이티브 메시징 호스트 `me.rhseung.vault`(`vault-native-host`)를 거친다. `vault browser install`이 설치된 브라우저마다 호스트 매니페스트를 쓴다. 확장 id는 매니페스트 공개 키로 고정한다(`extension/identity.json`, Firefox는 `vault@rhseung.me`).
- Firefox 빌드(`pnpm --dir extension run build:firefox`)는 MV2이고 최소 판은 140이다(`data_collection_permissions`가 140부터, 확장은 밖으로 보내는 데이터가 없어 `none`). 패스키 가로채기는 Chromium과 같은 MAIN world 콘텐츠 스크립트를 쓴다. Firefox는 128부터 MV2에서도 MAIN world를 받고, `<script>`로 넣으면 비동기로 붙어 페이지가 먼저 `navigator.credentials`를 부를 수 있어서다. CI `web` 작업이 빌드한 뒤 `web-ext lint`를 돌린다.
- 정식 Firefox는 서명된 확장만 설치하므로 AMO에 목록에 없는(unlisted) 채널로 서명한다: `vault run -- pnpm --dir extension run sign:firefox`(AMO API 키는 `WEB_EXT_API_KEY`, `WEB_EXT_API_SECRET`으로 vault.toml에 둔다). 개발 중에는 `about:debugging`에서 `.output/firefox-mv2/manifest.json`을 임시로 불러온다.
- Safari 확장은 앱 확장 핸들러(`BrowserBridge`)가 같은 일을 한다. 샌드박스 임시 예외로 `~/.vault` 소켓에만 닿는다.
- 확장이 부를 수 있는 동작은 `vault-core`의 `wire::browser` 허용 목록 하나로 정한다. 호출자는 늘 사람으로 보내고, 잠금 해제 요청은 입력을 비워 앱이 Touch ID를 띄우게만 한다.
- 폼 채우기는 데몬이 한다(`daemon.fill-candidates`, `daemon.fill`). 확장은 입력란 모양(폼 스냅숏과 같은 이름)만 보내고, 데몬이 `vault-autofill`로 분류하고 사이트 규칙을 적용해 항목을 고른 뒤 나뉜 칸과 드롭다운까지 계산한 값을 돌려준다. 주소가 저장된 항목은 그 사이트에서만, 닮은 도메인에서는 아무 로그인도 내지 않는다. 페이지 주소는 메시지 내용이 아니라 브라우저가 알려 준 보낸 쪽 주소를 쓴다.

**폼 분류 파이프라인**(`vault-autofill`): 사이트마다 다른 폼에 대응하려고 판단을 층으로 나누고, 층마다 파일 하나로 끼울 수 있게 한다. 확장(WASM), 맥 유니버설 자동완성, iOS가 같은 코드를 쓴다.

| 순서 | 층               | 선언                                                             | 하는 일                                                                                                                             |
| ---- | ---------------- | ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| 1    | 내 사이트 규칙   | 설정 항목(`autofill.learn`·`ignore`)                             | 사용자가 직접 고른 칸. 칸을 잠근다                                                                                                  |
| 2    | 번들 사이트 파일 | `catalog/sites/<도메인>.toml`                                    | 하드코딩. 호스트·경로와 칸 속성(id, name, 라벨, class, 순서 등)을 일치, 앞부분, 정규식으로 집어 종류, 채우지 않기, 가상 키패드 지정 |
| 3    | `autocomplete`   | 페이지                                                           | 표준 토큰이 있으면 거의 확정                                                                                                        |
| 4    | 휴리스틱         | `crates/autofill/src/heuristics/<이름>.rs`의 `HEURISTIC`(순서값) | 칸 사이 맥락: 비밀번호 칸 수, 주민번호 앞뒤, 나뉜 칸, 아이디는 비밀번호 앞 등                                                       |
| 5    | 키워드 점수      | `catalog/fill-kinds/*.toml`                                      | 라벨·속성 낱말                                                                                                                      |

- 1·2층이 정한 칸은 잠겨 휴리스틱이 덮지 못한다. 휴리스틱은 `Plan::set`으로만 고치고, 모든 변경이 기록돼 `Analysis::explain(칸)`으로 어느 층이 무엇을 정했는지 본다.
- 휴리스틱과 사이트 파일은 build.rs가 폴더를 읽어 등록한다. 목록 파일을 고치지 않는다.
- 회귀 테스트는 폼 스냅숏 하나가 파일 하나다(`crates/autofill/tests/forms/<이름>.json`: 칸 속성과 기대 종류, 값은 넣지 않는다). 사이트에서 안 되는 칸을 고칠 때는 스냅숏을 먼저 넣어 실패를 보이고, 사이트 파일이나 휴리스틱을 더해 통과시킨다. 다른 스냅숏이 깨지면 CI가 막는다.
- 사이트 파일은 휴리스틱으로 일반화할 수 없는 경우에만 쓴다. 같은 모양이 두 사이트 이상에서 보이면 휴리스틱으로 올린다.

**아이콘**: 사이트 파비콘은 기기가 사이트에서 직접 가져와(`/favicon.ico`, 웹 앱 매니페스트, `apple-touch-icon`) 암호화 캐시에 둔다. 외부 아이콘 서비스를 쓰면 금고의 도메인 목록이 그 서비스에 새기 때문이다. 후보 고르기는 `vault-core`(`items/site_icon.rs`)가 하고, 받기는 VaultKit `SiteIcons`가 쿠키 없는 세션으로 https만 쓴다. 캐시는 이 기기 키체인 키(`ThisDeviceOnly`)로 ChaCha20-Poly1305 봉인하고 파일 이름은 같은 키의 HMAC이라, 캐시만 봐서는 어떤 사이트인지 알 수 없다. 실패한 사이트는 사흘, 받은 아이콘은 30일 뒤 다시 받는다.

## 3. 암호화 키 설계

### 3.1 참고한 설계

| 항목             | 1Password                                                   | Bitwarden                                                          | Vault                                                          |
| ---------------- | ----------------------------------------------------------- | ------------------------------------------------------------------ | -------------------------------------------------------------- |
| 사용자가 아는 것 | 계정 비밀번호                                               | 마스터 비밀번호                                                    | 없음(기기 생체 인증·암호)                                      |
| 기기가 가진 것   | Secret Key(약 128비트, 기기에 저장, Emergency Kit에 인쇄)   | 없음                                                               | 루트 키(256비트, iCloud 키체인), 복구 키트에 복구 키           |
| 키 유도          | 2SKD: PBKDF2-SHA256 650,000회 결과와 HKDF(Secret Key)를 XOR | PBKDF2 600,000회 또는 Argon2id(64 MiB, 3회, 4스레드) → HKDF로 늘림 | 사람이 고른 비밀이 없어 느린 KDF가 필요 없음. HKDF로 용도 분리 |
| 데이터 키        | 금고마다 무작위 256비트 금고 키                             | 무작위 512비트 사용자 키, 조직마다 조직 키                         | 금고마다 무작위 256비트 금고 키                                |
| 항목 키          | 없음(금고 키로 바로 암호화)                                 | 항목마다 64바이트 항목 키                                          | 항목마다 무작위 256비트 항목 키                                |
| 대칭 암호        | AES-256-GCM                                                 | AES-256-CBC + HMAC(2번), 새 형식은 XChaCha20-Poly1305(7번)         | XChaCha20-Poly1305                                             |
| 공유             | 금고 키를 구성원의 RSA-OAEP 2048 공개키로 감쌈              | 조직 키를 구성원의 RSA-2048 공개키로 감쌈                          | 금고 키를 구성원의 X25519 공개키로 HPKE 봉인                   |
| 새 기기          | 기존 기기의 QR·링크로 Secret Key 전달, 또는 Emergency Kit   | 마스터 비밀번호(+ 기기 승인)                                       | iCloud 키체인, 최후 수단 복구 키트                             |

두 설계에서 가져온 원칙:

- **1Password**: 서버에 있는 데이터만으로는 아무것도 풀 수 없어야 한다. 1Password는 Secret Key를 서버에 보내지 않아 서버가 털려도 비밀번호를 무차별 대입할 수 없다. Vault는 사람이 고른 비밀 자체를 없애 같은 성질을 얻는다. CloudKit에는 루트 키로 감싼 키만 있고, 루트 키는 iCloud 키체인과 복구 키트에만 있다.
- **Bitwarden**: 항목마다 키를 두어 항목 이동, 공유, 키 교체 때 항목 키만 다시 감싸면 되게 한다. 새 암호문 형식에 XChaCha20-Poly1305를 쓴 것도 따른다.

### 3.2 키 계층

```text
루트 키 RK (256비트 무작위, 계정당 1개)
 ├─ iCloud 키체인 동기화 항목에 저장 (4.1)
 ├─ 복구 키 KR로 감싼 사본이 CloudKit KeyBundle 레코드에 (4.2)
 └─ HKDF-SHA256(RK, info="vault/v1/keybundle") → 키 묶음 키 KBK
     └─ KeyBundle 레코드 = AEAD(KBK, { 금고 키 목록, 계정 X25519 개인키, 계정 Ed25519 서명키 })
         └─ 금고 키 VK (금고마다 256비트 무작위, 금고 = CloudKit 존 하나)
             └─ 항목 키 IK (항목마다 256비트 무작위, AEAD(VK, IK)로 항목 레코드에 저장)
                 └─ 항목 내용 = AEAD(IK, 직렬화한 항목)
                 └─ 첨부파일 = AEAD(IK에서 HKDF로 나눈 파일 키, 파일)
```

- **루트 키**는 계정을 처음 만들 때 첫 기기에서 OS 난수(`getrandom`)로 만든다. 이것 하나만 있으면 금고 전체를 연다.
- **금고 키**를 루트 키와 분리한 이유: 가족·팀 금고를 공유할 때 금고 키만 남에게 주고 루트 키는 주지 않는다. 금고를 나갈 때 그 금고 키만 바꾼다.
- **항목 키**를 둔 이유: 항목을 다른 금고로 옮길 때 내용은 그대로 두고 항목 키만 새 금고 키로 다시 감싼다. 첨부파일이 큰 항목도 이동이 싸다.
- **용도 분리**: HKDF-SHA256, salt 없음. KBK는 info `vault/v1/keybundle`, 첨부파일 키는 항목 키에서 info `vault/v1/attachment/<첨부파일 ID>`. KeyBundle 평문은 범용 직렬화기를 거치지 않고 `배치 판 | X25519 비밀 | Ed25519 비밀 | 금고 수 | (ID 길이, ID, 금고 키)* | 옛 키 수 | (ID 길이, ID, 교체 시각, 금고 키)*`로 직접 써서 지울 수 있는 버퍼에만 둔다. AAD의 금고 자리에는 계정 ID, 레코드 자리에는 `keybundle`을 넣는다.
- **계정 키 쌍**: X25519(공유받을 때 금고 키를 받는 용도)와 Ed25519(승인 요청, 공유 초대에 서명). 공개키는 평문 레코드로 둔다.

### 3.3 암호와 형식

- **AEAD**: XChaCha20-Poly1305(`chacha20poly1305` 크레이트). 논스가 192비트라 매번 무작위로 뽑아도 충돌 걱정이 없다. AES-256-GCM은 96비트 논스라 같은 키로 무작위 논스를 많이 쓰면 위험하고, 기기마다 카운터를 맞추는 일은 오프라인 동기화에서 틀리기 쉽다.
- **연관 데이터(AAD)**: 형식 버전, 금고 ID, 레코드 ID, 레코드 종류를 넣는다. CloudKit 쪽에서 레코드를 바꿔치기하거나 다른 금고로 옮겨 붙이면 복호화가 실패한다.
- **암호문 형식**: `버전(1바이트) | 논스(24바이트) | 암호문 + 태그(16바이트)`. 버전이 바뀌어도 옛 암호문을 읽을 수 있게 버전마다 해석기를 둔다.
- **공유 봉인**: HPKE(RFC 9180, `hpke` 크레이트), 모드 Base, X25519 + HKDF-SHA256 + ChaCha20-Poly1305. 1Password와 Bitwarden은 RSA를 쓰지만 새로 만드는 시스템에서는 키가 작고 구현 실수 여지가 적은 X25519가 낫다.
- **직렬화**: 항목은 CBOR(`ciborium`)로 직렬화한 뒤 암호화한다. 필드마다 병합용 메타데이터(6.2)를 함께 담는다.
- **메모리**: 키와 평문은 `zeroize`로 지우고, 시크릿 타입은 `Debug`·`Display`에서 가린다.

Argon2id는 사람이 고른 비밀이 생길 때만 쓴다. 지금 설계에서는 루트 키와 복구 키 모두 무작위라 쓰지 않는다. 나중에 비밀번호로 여는 경로가 추가되면 Bitwarden 기본값(64 MiB, 3회, 4스레드) 이상으로 시작하고 매개변수를 KeyBundle에 저장해 올릴 수 있게 한다.

### 3.4 기기에서 여는 방법

1. 기기는 iCloud 키체인에서 루트 키를 읽는다.
2. 루트 키로 KeyBundle을 풀어 금고 키를 얻는다.
3. 금고 키 묶음을 기기의 Secure Enclave P-256 키로 감싸 로컬 키체인(`ThisDeviceOnly`)에 두고 접근 제어 `.biometryCurrentSet`(또는 `.userPresence`로 기기 암호 허용)을 건다.
4. 이후 잠금 해제는 Face ID, Touch ID, 기기 암호 중 하나다. 앱과 자동완성 확장은 App Group과 공유 키체인 그룹으로 같은 캐시와 키에 접근한다.
5. 봉인된 KeyBundle은 CloudKit 개인 DB 기본 존의 `KeyBundle` 레코드(이름 `keybundle`) 하나다. 기기는 받은 것을 App Group 폴더에 `KeyBundle.sealed`로 두고(맥은 프로필 허가 없이 열리는 팀 ID 접두사 그룹 `355BQ3ZQBM.me.rhseung.vault`, iOS는 `group.me.rhseung.vault`), 금고 키를 바꾸면 둘 다 덮어쓰고 사본도 새로 만든다.

구현(`VaultSession`): 사본이 있으면 생체 인증으로만 연다. 이때 인증을 취소하면 거기서 멈추고 루트 키 경로로 넘어가지 않는다(넘어가면 생체 인증을 건너뛰게 된다). 사본이 없을 때만 루트 키로 연다. 루트 키도 KeyBundle도 없으면 새 계정을 자동으로 만들지 않고 "새 금고 만들기"를 보인다. 새 기기에서 키체인 동기화가 늦게 오는 동안 다른 계정이 생기는 것을 막기 위해서다. 맥의 사본은 `.userPresence`로 감싸 Touch ID, Apple Watch, 기기 암호로 열린다. 생체 인증은 한 번만 묻는다. 여는 중에 또 부르면 하던 일을 함께 기다리고, 공유 금고 찾기처럼 네트워크가 필요한 일은 잠금 화면을 걷은 뒤에 한다.

(추측) iCloud 동기화 키체인 항목에는 생체 인증 접근 제어를 걸 수 없다(`kSecAttrSynchronizable`은 `ThisDeviceOnly`와 `SecAccessControl`을 함께 못 씀). 그래서 동기화되는 루트 키는 `AfterFirstUnlock`으로 두고, 앱은 루트 키를 처음 한 번만 읽어 3번의 생체 인증 사본을 만든다. 평소 열 때는 동기화 항목을 건드리지 않는다.

에이전트 grant용 키는 별도다([developer-secrets.md](developer-secrets.md#54-잠금-상태에서도-쓰는-방법)).

### 3.5 CloudKit이 보는 것

존 이름(무작위 ID), 레코드 ID와 종류, 크기, 생성·수정 시각, 계정 공개키. 항목 이름, URL, 값, 필드 라벨, 폴더 이름은 모두 암호문이다.

`encryptedValues`를 쓰지 않는 이유: 이 기능의 키는 사용자의 iCloud 키체인에 있어서, 키체인이 초기화되면 CloudKit이 `zoneNotFound`와 `userDidResetEncryptedDataKey`를 돌려주고 데이터가 영구히 사라진다. 우리 암호문을 일반 필드에 두면 키체인이 초기화돼도 레코드는 남고, 복구 키트로 다시 열 수 있다.

## 4. 새 기기에서 금고 열기

새 아이폰을 사거나 맥을 초기화하면, CloudKit에서 암호문은 내려오지만 그 기기에는 암호문을 풀 열쇠(루트 키)가 없다. 열쇠를 새 기기로 가져오는 방법을 정한다. 사용자가 고른 조합(2026-12-18)은 아래다.

| 경로                 | 언제                                      | 동작                                                                      |
| -------------------- | ----------------------------------------- | ------------------------------------------------------------------------- |
| iCloud 키체인 (평소) | 같은 Apple 계정으로 로그인한 새 기기      | 루트 키가 키체인과 함께 내려와 Vault가 바로 열린다. 이후 Face ID·Touch ID |
| 복구 키트 (최후)     | iCloud 키체인이 초기화됐거나 꺼져 있을 때 | 복구 키를 입력하거나 QR을 스캔해 KeyBundle의 복구용 사본을 푼다           |
| 기존 기기 승인       | 만들지 않음. 자리만 남김                  | KeyBundle의 열쇠 슬롯 목록에 슬롯 종류를 추가하는 방식으로 나중에 붙인다  |

### 4.1 iCloud 키체인

- 루트 키를 `kSecAttrSynchronizable = true`, 공유 `kSecAttrAccessGroup`인 일반 암호 항목으로 저장한다. iOS 14, macOS 11, watchOS 7 이상에서 동기화된다.
- iCloud 키체인은 종단 암호화라 Apple도 내용을 볼 수 없다. Apple 암호 앱이 같은 방식으로 비밀번호를 옮긴다.
- 대가: iCloud 키체인을 열 수 있는 사람(Apple 계정 + 신뢰된 기기의 암호)은 Vault도 열 수 있다. 1Password의 Secret Key처럼 두 번째 비밀이 없다. Apple 암호 앱과 같은 수준을 받아들이고, 대신 Apple 계정에 강한 암호와 보안 키를 쓴다.

### 4.2 복구 키트

- 계정을 만들 때 256비트 무작위 복구 키 KR을 따로 만든다. 사람이 읽을 수 있게 Crockford Base32로 4자씩 끊어 보이고 같은 값을 QR로 넣는다.
- 256비트를 5비트씩 끊으면 52자(4자씩 13묶음)에 4비트가 남는다. 남는 4비트에 SHA-256(KR)의 앞 4비트를 넣어 옮겨 적을 때 생긴 오타를 잡는다. 입력은 대소문자, 공백, 하이픈을 가리지 않고 I·L은 1, O는 0으로 읽는다. QR 내용은 `VAULT-RECOVERY:` 뒤에 52자다.
- KeyBundle 옆 `RecoverySlot` 레코드에 `AEAD(HKDF(KR, "vault/v1/recovery"), RK)`를 둔다. KR은 무작위라 느린 KDF가 필요 없다.
- 키트는 PDF 한 장이다. 복구 키, QR, 만든 날짜, 계정 ID가 들어간다. 인쇄하거나 Vault 밖 안전한 곳에 둔다. 앱은 처음 설정 끝에 키트를 만들고, 설정에서 다시 만들 수 있다. 다시 만들면 새 KR로 슬롯을 바꾸고 옛 키트는 쓸모없어진다.
- 앱 화면에는 복구 키를 다시 보여 주지 않는다. 잃어버렸으면 새로 만든다.

### 4.3 경우별 결과

| 상황                                              | 결과                                                                                     |
| ------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| 기기를 새로 삼, iCloud 키체인 켜짐                | 로그인만 하면 열림                                                                       |
| iCloud 키체인 초기화 또는 꺼짐                    | 복구 키트로 엶. 연 뒤 루트 키를 다시 키체인에 넣음                                       |
| 기기 하나를 잃어버림                              | 나의 찾기로 지움. 그 기기의 로컬 사본은 생체 인증 없이 못 씀. 원하면 금고 키를 교체(4.4) |
| Apple 계정 자체를 잃음                            | CloudKit 데이터도 함께 잃음. 암호화 백업 파일(아래)과 복구 키트로 복원                   |
| 복구 키트를 잃음, 기기는 있음                     | 설정에서 새 키트를 만듦                                                                  |
| 복구 키트와 iCloud 키체인을 모두 잃고 기기도 없음 | 복구할 수 없음. 뒷문은 없다                                                              |

**암호화 백업**: Apple 계정을 잃는 경우를 위해 macOS 앱이 정기적으로 금고 전체를 루트 키로 암호화한 백업 파일을 사용자가 고른 폴더(외장 디스크 등)에 쓴다. 복구 키트로 열 수 있다. 복구 슬롯은 CloudKit 기본 존의 `recoveryslot` 레코드와 이 기기 파일에 두고, 새 키트를 만들면 둘 다 덮어쓴다.

### 4.4 금고 키 교체

기기를 잃었거나 공유 구성원이 나갔을 때 쓴다. 새 금고 키를 만들고, 모든 항목 키를 새로 만들어 내용을 다시 암호화한다. 항목 키만 다시 감싸면 잃은 기기에 남은 옛 항목 키로 여전히 풀 수 있어서다. 개인 금고 크기(수천 항목)면 몇 초 안에 끝난다(추측).

순서:

1. 교체하는 기기는 먼저 CloudKit 변경을 모두 받아 최신 판에서 시작한다.
2. 코어가 새 금고 키와 새 항목 키로 모든 `Item`과 `Device` 레코드를 봉인한다. 다 봉인한 뒤에야 메모리의 키 묶음을 바꾸므로 중간에 실패하면 아무것도 바뀌지 않는다.
3. 바뀐 `KeyBundle`을 먼저 저장하고, 그다음 레코드를 보낸다. 레코드가 먼저 가면 묶음을 아직 못 받은 기기가 새 레코드를 열지 못한다.
4. 옛 금고 키는 `KeyBundle` 안에 교체 시각과 함께 30일 남긴다(배치 판 2). 교체를 모르고 옛 키로 봉인한 다른 기기의 레코드가 와도 받는 쪽이 옛 키로 열어 합친 뒤 새 키로 다시 올린다. 30일이 지나면 옛 키를 버린다.

## 5. 데이터 모델

금고 하나는 CloudKit 커스텀 존 하나다. 개인 금고는 개인 DB의 존이고, 가족·팀 금고는 `CKShare`로 존 전체를 공유한다(6.4).

| 레코드 종류    | 내용                                                        |
| -------------- | ----------------------------------------------------------- |
| `KeyBundle`    | 루트 키로 암호화한 금고 키 목록과 계정 개인키. 계정에 하나  |
| `RecoverySlot` | 복구 키로 감싼 루트 키                                      |
| `Account`      | 계정 X25519·Ed25519 공개키(평문)                            |
| `Item`         | 감싼 항목 키, 암호화한 항목(CBOR), 스키마 버전              |
| `Attachment`   | 첨부파일 암호문을 `CKAsset`으로. 항목 레코드가 참조         |
| `Device`       | 기기 이름, 종류, 서명 공개키(암호화). 승인과 기기 목록용    |
| `Approval`     | 에이전트·CLI 승인 요청과 응답(암호화, 서명). 짧게 살고 지움 |
| `Tombstone`    | 영구 삭제한 항목 ID와 삭제 시각. 30일 뒤 지움               |

CloudKit 레코드는 자산을 빼고 1 MB까지라, 큰 메모나 문서는 첨부파일로 돌린다. 코어는 항목 내용(CBOR)이 900 KB를 넘으면 봉인을 거부하고, 화면은 그 값을 첨부파일로 옮기게 한다.

레코드 필드(코어 `sync::record::RecordType`, VaultKit `CloudKitSchema`가 같은 목록을 쓰고 테스트로 맞춘다):

| 레코드 종류                                       | 필드                                                             |
| ------------------------------------------------- | ---------------------------------------------------------------- |
| `KeyBundle`, `RecoverySlot`, `Device`, `Approval` | `layout`(정수, 형식 판), `sealed`(암호문)                        |
| `Account`                                         | `exchangeKey`, `signingKey`(공개키)                              |
| `Item`                                            | `schema`(정수), `key`(금고 키로 감싼 항목 키), `content`(암호문) |
| `Attachment`                                      | `item`(항목 레코드 참조), `content`(`CKAsset` 암호문)            |
| `Tombstone`                                       | `deletedAt`(정수, ms). 레코드 이름이 지운 항목 ID                |

존 이름은 `vault-<금고 ID>`다. 항목을 고칠 때는 이전 레코드의 항목 키를 그대로 쓴다(첨부 키가 항목 키에서 나오기 때문).

첨부파일(구현): 파일 칸의 값은 `{"name", "size", "type", "attachment"}` JSON이고, 파일 본문은 `file-<첨부 ID>` 이름의 `Attachment` 레코드에 둔다. 가져오기로 들어온 512 KB 이하 파일은 `attachment` 대신 `data`(base64)로 칸 안에 들어 있다. 암호문은 항목 키에서 나눈 파일 키로 봉인하고, AAD의 금고 자리에 항목 ID, 레코드 자리에 첨부 ID를 넣는다(종류 `Attachment`). 금고 대신 항목에 묶어서 다른 금고로 옮겨도 파일은 다시 봉인하지 않는다. `item` 참조는 `deleteSelf`라 항목 레코드를 지우면 CloudKit이 첨부도 지운다. 새 항목은 파일을 붙일 때 먼저 봉인해 항목 키를 정한다. 금고 키 교체나 옛 금고 키로 감싼 레코드 때문에 항목 키가 바뀌면 VaultKit이 옛 키로 연 파일을 새 키로 다시 봉인해 올린다. 로컬 사본도 암호문만 두고, 열어 볼 때만 평문을 임시 폴더에 써서 잠글 때 지운다. 한 파일은 100 MB까지.

항목은 "유형 + 섹션 + 필드"다([product.md 2절](product.md#2-아이템)). 필드에는 종류(텍스트, 숨김, 날짜, URL, 이메일, 전화, OTP, 파일 등), 라벨, "채울 종류", 순서가 있다. 유형은 CXF 항목 유형에 맞춘다.

필드는 값과 함께 종류, 라벨, 섹션, 위치, 숨김 덮어쓰기, 다시 인증 여부를 갖는다. 타입 템플릿에 있는 필드는 종류와 라벨을 비워 두고 타입 정의에서 읽으며, 사용자 정의 필드는 둘을 직접 적는다. 종류는 문자열로 저장해 새 판이 더한 종류를 옛 판이 읽어도 항목이 깨지지 않는다. 섹션은 항목 안의 `sections` 맵(라벨, 위치)이다. 필드와 섹션의 위치는 분수 인덱스 문자열이라, 하나를 옮기면 그 원소의 위치 하나만 바뀐다. 섹션을 지우면 그 안의 필드도 지운다.

| 우리 항목                 | CXF 유형                 | 주요 필드                                                             | 자동완성 대상              |
| ------------------------- | ------------------------ | --------------------------------------------------------------------- | -------------------------- |
| 웹·앱 로그인              | `basic-auth`             | 아이디, 비밀번호, URL 목록(앱은 `app://<bundle id>`)                  | 웹, 앱, 맥 유니버설        |
| 2FA 코드                  | `totp`                   | `otpauth://` 시드. 코드는 기기에서 계산                               | 인증 코드 칸, 확장, 워치   |
| 복구 코드                 | `custom-fields` + `file` | 코드 목록과 사용 여부, 원본 PDF·사진                                  | 복사                       |
| 패스키                    | `passkey`                | credential ID, 알고리즘, PKCS#8 개인키, RP ID, user handle, 표시 이름 | 시스템 패스키 제공자, 확장 |
| 신용·체크카드             | `credit-card`            | 번호, 유효기간, CVC, 소유자                                           | 결제 폼                    |
| 주민등록증, 신분증        | `identity-document`      | 번호, 발급일, 발급 기관                                               | 본인 확인 폼, 텍스트 삽입  |
| 운전면허                  | `drivers-license`        | 번호, 종별, 갱신일, 암호일련번호                                      | 같음                       |
| 여권                      | `passport`               | 번호, 만료일, 국적                                                    | 항공권·비자 폼             |
| 이름·주소                 | `person-name`, `address` | 한국 형식 우선, 영문 병기                                             | 회원가입·배송 폼           |
| 은행 계좌                 | `custom-fields`          | 은행, 계좌번호, 예금주                                                | 송금·환불 폼, 텍스트 삽입  |
| API 토큰                  | `api-key`                | 키, 엔드포인트. 필드 이름이 환경 변수 후보                            | CLI, 셸 플러그인           |
| 환경 변수 묶음            | `custom-fields`          | 키, 값, 타입                                                          | `vault run`                |
| 데이터베이스              | `custom-fields`          | 종류, 호스트, 포트, DB, 사용자, 비밀번호, SSL, SSH 터널               | 접속 버튼, CLI             |
| Wi-Fi                     | `wifi`                   | SSID, 보안 방식, 암호, 숨김 여부                                      | 접속 버튼                  |
| SSH 키                    | `ssh-key`                | 개인키, 공개키, 지문                                                  | SSH 에이전트               |
| 소프트웨어 라이선스, 메모 | `custom-fields`, `note`  | 자유 필드                                                             | 복사                       |

CXF에 대응 유형이 없는 항목(계좌, env 묶음, DB)은 `custom-fields`로 내보내고, 우리 유형 이름을 확장 필드로 함께 넣어 Vault끼리는 그대로 돌아온다.

민감 필드는 숨김 종류로 저장하고, 보이거나 입력하기 전에 생체 인증을 다시 요구할 수 있다(필드별 설정).

사이트별 필드 매핑 규칙, 앱별 채우기 방법, 사이트 비밀번호 정책 학습 결과 같은 설정도 같은 방식으로 암호화한 `Settings` 항목에 담아 동기화한다. 설정 항목은 금고마다 하나로 ID가 `settings`로 정해져 있어 두 기기가 따로 만들어도 한 레코드로 합쳐지고, 규칙 하나가 필드 하나라 필드 단위 병합을 그대로 쓴다. 항목 목록, 검색, 내보내기, 참조에서는 보이지 않고 동기화, 백업, 키 교체에만 들어간다.

## 6. 동기화, 충돌, 공유

### 6.1 CKSyncEngine

- iOS 17, macOS 14, watchOS 10의 `CKSyncEngine`을 쓴다. 전송 일정, `CKDatabaseSubscription` 무음 푸시, 일시적 오류 재시도, 계정 변경 감지를 맡는다.
- 앱이 할 일: 엔진 상태 직렬화 값을 저장, 보낼 변경 목록 관리(한 번에 250레코드까지), 받은 레코드를 `vault-core`로 풀어 로컬 캐시에 반영, `serverRecordChanged` 충돌 병합(6.2).
- 엔타이틀먼트: iCloud(CloudKit), 원격 알림(백그라운드 모드). 모든 타깃이 같은 컨테이너 `iCloud.me.rhseung.vault`(번들 ID `me.rhseung.vault`에 맞춤)를 쓴다. 엔타이틀먼트는 `project.yml`에 적는다.
- 자동완성 확장은 CloudKit에 직접 쓰지 않는다. 확장에서 생긴 변경(새 로그인 저장, 패스키 등록)은 App Group의 대기열에 넣고 본 앱이 보낸다. (추측) 확장 안에서 CKSyncEngine을 돌리면 프로세스 수명이 짧아 상태가 꼬인다.
- 워치는 CloudKit을 직접 쓰지 않고 아이폰에서 WatchConnectivity로 필요한 항목만 받는다.
- 구현(`VaultKit/Sync`): `VaultSync` 액터가 `CKSyncEngine` 대리자다. 보낼 레코드는 보낼 때 코어가 봉인하고(이전 레코드의 항목 키를 다시 씀), 받은 레코드는 코어가 열어 내 판과 합친다. 합친 결과가 받은 판과 다르면 다시 올린다. `serverRecordChanged`는 서버 레코드를 받아 합친 뒤 다시 보낸다.
- 로컬 사본(`RecordCache`)은 CloudKit에 올리는 것과 같은 암호문과 시스템 필드다. 잠긴 동안에도 들고 있다가 잠금을 풀면 `loadCache`로 코어에 넣는다. 그래서 오프라인에서도 마지막 사본으로 동작한다. 엔진 상태도 같은 폴더에 저장한다.
- 영구 삭제는 `Item` 레코드 삭제와 함께 `tomb-<항목 ID>` 이름의 `Tombstone` 레코드를 보낸다.
- 코어 상태는 받은 묘비를 30일 기억해 그 항목의 `Item` 레코드가 다시 와도 넣지 않는다. 30일이 지나면 `pruneTombstones`가 묘비를 놓고 앱이 `Tombstone` 레코드를 지운다.
- 휴지통은 항목의 `trashed_ms` 필드(LWW)다. 휴지통 항목은 목록, 참조 읽기, 자동완성, 가져오기 중복 비교에서 빠지고, 비우거나 영구 삭제할 때만 묘비가 생긴다.
- 기기 목록은 `device-<기기 ID>` 이름의 `Device` 레코드다. 내용(이름, 종류, 서명 공개키, 추가·마지막 사용 시각)은 금고 키로 봉인한다. 기기를 목록에서 빼도 그 기기가 이미 받은 금고 키는 남으므로 금고 키 교체(4절)를 이어서 권한다.
- 확장의 대기열(`PendingQueue`)에는 봉인한 레코드만 넣는다. App Group 폴더에 평문을 두지 않는다.
- iCloud 로그아웃이나 계정 전환이면 로컬 사본을 지우고 코어를 잠근다.

### 6.2 충돌 병합

두 기기가 오프라인에서 같은 항목을 고치면, 나중에 보낸 쪽이 CloudKit에서 `serverRecordChanged`를 받는다. 이때 서버 레코드와 내 레코드를 둘 다 풀어 병합하고 다시 보낸다. 병합은 CRDT(충돌 없는 복제 자료형) 규칙을 따른다.

**항목 = 필드별 LWW 레지스터의 맵**. 필드 하나하나가 "마지막에 쓴 값이 이기는" 레지스터이고, 항목은 필드 ID → 레지스터의 맵이다. 그래서 맥에서 비밀번호를, 아이폰에서 메모를 고치면 둘 다 살아남는다. 항목 전체를 한 덩어리로 덮어쓰면 한쪽 변경이 통째로 사라진다.

**타임스탬프 = 하이브리드 논리 시계(HLC)**: `(물리 시각 ms, 카운터, 기기 ID)`. 받은 레코드의 HLC를 보면 내 시계를 그 뒤로 당긴다. 기기 시계가 틀려도 "본 것보다 나중에 쓴 것"이 항상 큰 값을 받아, 인과 순서가 뒤집히지 않는다. 같은 값이면 기기 ID로 정해 모든 기기가 같은 결과를 낸다.

**진짜 동시 수정은 버리지 않는다**: LWW는 동시에 쓴 값 하나를 조용히 버린다(Zawirski 외, "Eventually Consistent Register Revisited"). 비밀번호 같은 필드에서는 치명적이다. 그래서 필드마다 "편집을 시작할 때 본 HLC"(기준 HLC)를 함께 저장한다. 두 쪽이 같은 기준에서 각자 바꿨으면 동시 수정이다. 이때 HLC가 큰 값을 현재 값으로 두고, 진 값은 그 항목의 필드 기록(비밀번호 기록과 같은 곳)에 넣는다. 다중 값 레지스터처럼 두 값을 모두 보존하되, 화면은 하나만 보인다.

필드 종류별 규칙:

| 대상                          | 규칙                                                                                |
| ----------------------------- | ----------------------------------------------------------------------------------- |
| 일반 필드 값, 라벨, 숨김 여부 | 각각 LWW + HLC. 진 동시 수정 값은 필드 기록으로                                     |
| 필드 추가·삭제                | 삭제는 HLC가 달린 묘비. 삭제와 수정이 동시면 HLC가 큰 쪽                            |
| 필드·URL 순서                 | 원소마다 분수 인덱스(fractional index) 위치를 LWW로. 동시 삽입도 둘 다 남음         |
| 복구 코드 사용 여부           | 한 번 true면 계속 true(OR)                                                          |
| 패스키 서명 카운터            | 최댓값                                                                              |
| 비밀번호·필드 기록            | 합집합, 최근 N개                                                                    |
| 휴지통 이동                   | `trashed` 필드 LWW                                                                  |
| 영구 삭제                     | `Tombstone` 레코드. 삭제 후 다른 기기의 오래된 수정이 와도 되살리지 않음(30일 보관) |
| 항목 키, 금고 이동            | 이동은 원래 레코드 삭제 + 새 존에 생성. 항목 ID를 유지해 병합이 이어짐              |

구현에서 정한 것:

- 항목은 레지스터마다 `stamps`(쓴 시각 `at`, 쓸 때 보던 시각 `base`)를 갖는다. 키는 `title`, `type`, `f/<필드>/<속성>`, `s/<섹션>/<속성>`이다. 액션은 값만 바꾸고, 레지스트리가 이전 판과 비교해 바뀐 레지스터에만 시각을 찍는다.
- HLC는 기기 쪽 `Clock`이 만든다. 앱은 `Core`가, `vaultd`는 데몬이 시계를 들고, 받은 항목의 시각을 볼 때마다 당긴다.
- 지운 필드와 섹션은 `removed`(묘비)와 `dead_fields`·`dead_sections`로 옮긴다. 값은 비우고 라벨, 종류, 시각은 남긴다. 그래야 지우기 전 판으로 고친 다른 기기의 쓰기와 어떤 순서로 합쳐도 같은 결과가 난다. 묘비보다 나중에 쓴 레지스터가 있으면 필드가 살아나고, 값이 묘비보다 오래됐으면 빈 값으로 살아난다.
- 합칠 때 진 값은 모두 `history`에 넣고, 화면에 보일 "동시 수정으로 진 값"은 읽을 때 거른다(현재 값이나 다른 쓰기가 이미 본 값, 현재 값과 같은 값을 뺀다). 합칠 때 거르면 합친 순서에 따라 기록이 달라진다. 필드마다 최근 20개, 묘비보다 오래된 기록은 버린다.
- 복구 코드 값은 `[{"code": "...", "used": true}]` JSON이고, 이긴 쪽 목록에서 같은 코드가 한쪽에서라도 쓰였으면 쓴 것으로 둔다.
- 패스키 서명 카운터 최댓값은 패스키 필드 값 형식을 정할 때 같은 방식(`MergeRule`)으로 넣는다.

Automerge·Yjs 같은 범용 CRDT 라이브러리는 쓰지 않는다. 값이 짧은 원자 값이라 글자 단위 병합이 필요 없고, 변경 기록이 계속 쌓이며, 우리는 항목을 통째로 암호화해야 한다. 병합 함수는 `vault-core`에 있고 교환·결합·멱등 법칙을 속성 기반 테스트(`proptest`)로 검증한다.

### 6.3 푸시와 승인

- CloudKit 구독의 무음 푸시가 "바뀐 게 있다"만 알리고, 기기가 가져온다. 우리 APNs 서버는 없다.
- 에이전트·CLI 승인: 맥에서 15초 안에 답이 없으면 맥 앱이 `vaultd`의 대기 요청(`daemon.remote-records`, 값 없이 이름만)을 금고 키로 봉인해 `Approval` 레코드로 올린다. 아이폰과 워치는 푸시를 받아 열어 보고, 같은 레코드의 `answer`에 **기기 서명 키**(기기 목록의 Ed25519 공개키, 비밀 반쪽은 그 기기 키체인)로 서명한 답을 쓴다. 서명은 승인 id, 답, 범위, 기간, 기기, 시각을 묶는다. 맥 앱은 답을 믿지 않고 `daemon.decide-remote`로 넘기며, `vaultd`가 기기 키로 서명과 10분 시효를 확인한 뒤 진행한다. 같은 답을 다시 보내도 요청이 이미 끝나 거절된다. 계정 서명키 대신 기기 키를 쓰는 것은 어느 기기가 승인했는지 남기고 잃어버린 기기를 목록에서 빼면 바로 승인하지 못하게 하려는 것이다. `vaultd`는 잠겨 있어도 마지막으로 풀렸을 때의 승인 기기 공개키로 확인한다. (추측) CloudKit 푸시는 수 초 지연될 수 있다.

### 6.4 가족·팀 공유

- 공유 금고 = 존 하나를 `CKShare`로 공유. 참여자는 자기 공유 DB에서 같은 존을 본다.
- 금고 키는 참여자의 X25519 공개키로 HPKE 봉인해 `ShareKey` 레코드로 존에 둔다. 처음 초대할 때 서로의 공개키 지문을 한 번 확인한다(얼굴 보고 QR, 또는 숫자 비교).
- 구성원이 나가면 금고 키를 교체한다(4.4).
- 구현(코어): `ShareKey` 레코드(`sharekey-<키 ID>`, 받는 사람마다 하나)는 `판(1) | HPKE 캡슐(32) | 서명(64) | 암호문`이다. HPKE info는 `vault/v1/sharekey`, AAD는 금고 ID와 레코드 이름(종류 `ShareKey`)이다. 보낸 사람이 info, AAD, 캡슐, 암호문 위에 계정 Ed25519 키로 서명하고, 보낸 사람 공개키는 레코드에 평문(`fromExchangeKey`, `fromSigningKey`)으로 둔다. 받는 쪽은 안전 번호로 확인한 보낸 사람 키와 같을 때만 연다. 봉인만으로는 공유 존에 쓸 수 있는 누구나 가짜 금고 키를 넣을 수 있어서다.
- 구성원은 공유를 받으면 자기 공개키를 `Member` 레코드(`member-<키 ID>`, 평문 공개키)로 존에 쓴다. 키 ID는 `SHA-256("vault/v1/fingerprint" | X25519 | Ed25519)`의 앞 16바이트 16진수다.
- 안전 번호: 같은 해시를 5바이트씩 끊어 100000으로 나눈 다섯 자리 6묶음이 한 사람 몫(30자리)이고, 두 사람 몫을 작은 것부터 이어 60자리를 둘이 같이 본다. QR은 `VAULT-MEMBER:` 뒤에 두 공개키를 Base32로 담아, 찍은 쪽이 번호를 다시 계산한다.
- 공유 금고 이름은 `VaultInfo` 레코드(`vaultinfo`) 하나에 금고 키로 봉인한다(종류 `VaultInfo`).
- 공유 금고 키도 내 `KeyBundle`의 금고 목록에 들어간다. 앱은 금고마다 코어를 하나씩 두되 키 묶음을 함께 쓴다. 하나를 잠그면 모두 잠긴다. 나가면 그 금고 키만 묶음에서 뺀다.
- `vault.toml`의 팀 시크릿은 공유 금고 참조 또는 age `sealed`로 처리한다([developer-secrets.md](developer-secrets.md)).

### 6.5 비상 접근

- 비상 연락인 한 명 = 내 개인 DB의 `emergency-<ID>` 존 하나를 그 사람과 `CKShare`(읽기·쓰기)로 공유한다. 연락인은 앱에서 자기 `VAULT-MEMBER:` 코드를 보내고, 주인은 그 코드로 안전 번호를 맞춰 본 뒤 연락인을 둔다.
- 레코드(모두 평문 공개키, 시각, 서명): `grant`(`EmergencyGrant`: 두 사람 공개키, 대기 시간), `request`(`EmergencyRequest`: 요청 시각과 연락인 서명), `denial`(`EmergencyDenial`: 거절 시각과 주인 서명), `release`(`EmergencyRelease`: 넘긴 시각과 개인 금고 공유 링크). 서명 내용은 `vault/v1/emergency-request` 또는 `vault/v1/emergency-denial`, 0, 존 이름, 0, 시각(밀리초, 빅엔디언 8바이트)이다. 존에는 두 사람 모두 쓸 수 있어 서명이 맞는 요청과 거절만 센다.
- 상태: 요청이 없으면 대기 없음, 요청 뒤에 한 거절이 있으면 거절, 요청 시각 + 대기 시간 전이면 대기, 지나면 넘길 때다. 요청 전에 한 거절은 새 요청을 막지 않는다.
- 넘기기는 주인 기기가 한다(서버가 없다). 앱은 잠금을 푼 동안 15분마다 확인하고, 때가 되면 내 개인 금고 존에 연락인 몫 `ShareKey`와 이름 `VaultInfo`를 쓰고, 개인 금고 존을 존 전체 `CKShare`로 연락인에게 읽기 전용으로 공유한 뒤 그 링크를 `release`에 남긴다. 연락인 앱은 링크를 받아 들이고, 요청할 때 번호를 맞춰 본 주인 키를 발신자로 고정해 금고 키를 바로 받는다(6.4와 같은 흐름).
- 주인의 기기가 모두 꺼져 있으면 넘어가지 않는다. 연락인을 빼면 개인 금고 공유에서도 빠지지만, 이미 받아 간 사본은 금고 키를 바꿔야 막힌다(4.4).

### 6.6 일회용 공유 링크

(추측) 암호문을 CloudKit 공개 DB에 무작위 ID로 올리고, 복호화 키는 URL 조각(`#` 뒤, 서버로 가지 않음)에 넣는다. 받는 사람은 정적 페이지(GitHub Pages)에서 CloudKit JS로 암호문을 받아 브라우저에서 푼다. 만료는 보낸 기기가 레코드를 지우는 방식이라 정확한 시각을 서버가 강제하지 못하고, 조회 수 제한도 강제할 수 없다. 구현 전에 CloudKit JS 공개 DB 읽기 조건을 확인한다.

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
| `SupportsGeneratePasswordCredentials`                                          | 가입 폼 비밀번호 만들기             | iOS 26.2 (macOS 없음)          |
| `SupportsSavePasswordCredentials`                                              | 폼에 쓴 비밀번호 저장               | iOS 26.2 (macOS 없음)          |

진입점:

- `prepareCredentialList(for:requestParameters:)`: 사용자가 목록에서 앱을 눌렀을 때 비밀번호·패스키 선택 UI.
- `provideCredentialWithoutUserInteraction(for:)`: QuickType 제안을 탭했을 때 UI 없이 응답. 잠겨 있으면 `userInteractionRequired`로 거절하고 `prepareInterfaceToProvideCredential(for:)`로 넘어간다.
- `prepareInterface(forPasskeyRegistration:)`: 새 패스키 등록 UI.
- `prepareInterfaceForExtensionConfiguration()`: 설정에서 처음 켰을 때의 초기 화면.
- `prepareInterface(for: ASSavePasswordRequest)`, `performWithoutUserInteraction(generatePasswordsRequest:)`: 비밀번호 저장·생성 요청(도입 버전 문서 미표기).
- `report…` 메서드 4종: 아이디 변경, 패스키 폐기, 비밀번호 미사용 신호. `ASCredentialUpdater`의 신호로 금고를 최신으로 유지한다.

Vault의 구현:

- 확장은 App Group의 레코드 사본(`Records/`)을 이 기기 사본(Secure Enclave, Touch ID·Apple Watch·기기 암호 중 사용자가 고른 것)으로 열어 읽는다. 확장에서 바뀐 항목(패스키 등록, 서명 카운터)은 봉인해 `pending/`에 넣고, 본 앱이 열릴 때 CloudKit에 보낸다.
- 비밀번호는 `autofill.provider-password`(reveal), 패스키는 `autofill.passkey-get`·`passkey-create`에 시스템이 준 `client_data_hash`를 넘긴다. 이때 clientDataJSON은 돌려주지 않는다.
- 목록은 `autofill.provider-identities`로 만들어 금고를 열 때마다 `ASCredentialIdentityStore`를 통째로 바꾼다.
- 신호(`reportUnknownPublicKeyCredential`, `reportAllAcceptedPublicKeyCredentials`, `reportPublicKeyCredentialUpdate`)는 `autofill.passkey-signal`로 반영한다. 사이트가 버린 키만 든 항목은 휴지통(30일)으로 보내고, 비밀번호도 든 항목은 그대로 둔다. 금고가 잠겨 있으면 App Group `signals/`에 적어 두었다가 다음에 열 때 반영한다.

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

- **등록**: 시스템이 `prepareInterface(forPasskeyRegistration:)` 호출. `ASPasskeyCredentialRequest`에 RP ID, 사용자 이름, userHandle, clientDataHash, 지원 알고리즘, 확장 입력(`prf`, `largeBlob`). `vault-core`가 키 쌍(ES256)을 만들고 attestation 객체를 구성해 `ASPasskeyRegistrationCredential`로 돌려준다. 개인키는 패스키 항목에 암호화해 동기화하고 `ASPasskeyCredentialIdentity`를 등록한다.
- **사용**: 저장된 개인키로 authenticatorData + clientDataHash에 서명해 `ASPasskeyAssertionCredential`로 돌려준다. 서명 카운터는 Vault가 만든 패스키에서 0으로 고정한다. 여러 기기가 같은 키로 서명해 단조 증가를 보장할 수 없고, 0이면 RP가 카운터 검사를 건너뛴다. 가져온 패스키처럼 이미 0이 아닌 카운터만 서명할 때마다 1 올리고, 병합은 최댓값을 쓴다. authenticatorData 플래그는 UP, UV, BE, BS를 켠다.
- **조건부 등록**(iOS 18 / macOS 15): 비밀번호 로그인 직후 `requestStyle: .conditional` 요청이 오면 `performWithoutUserInteractionIfPossible(passkeyRegistration:)`로 묻지 않고 만든다. 방금 우리가 비밀번호를 채운 경우에만 허용된다.
- **PRF·largeBlob**: `ASPasskeyCredentialExtensionInput`/`Output`.
- **AAGUID**: 우리만의 AAGUID를 정하고 FIDO 커뮤니티 목록 등록을 고려한다(필수 아님).

### 7.4 OTP와 텍스트 삽입

OTP([문서](https://developer.apple.com/documentation/authenticationservices/providing-one-time-passcodes-to-autofill)): `ProvidesOneTimeCodes`. `.oneTimeCode` 요청에 `completeOneTimeCodeRequest(using:)`로 같은 도메인 로그인의 TOTP 코드를 돌려준다. 목록은 `prepareOneTimeCodeCredentialList(for:)`. 일부 사이트에서 서비스 식별자가 비거나 분기가 호출되지 않는다는 보고가 있다([포럼 1](https://developer.apple.com/forums/thread/771948), [포럼 2](https://developer.apple.com/forums/thread/782865)).

텍스트 삽입: `ProvidesTextToInsert`, `prepareInterfaceForUserChoosingTextToInsert()`, `completeRequest(withTextToInsert:)`. 필드를 자동 인식하는 기능이 아니라 사용자가 항목과 필드를 고르는 방식이다. macOS에서는 동작하지 않는다는 질문에 Apple이 피드백만 요청했다([포럼](https://developer.apple.com/forums/thread/769017)), 간헐적 실패 보고도 있다([포럼](https://developer.apple.com/forums/thread/776124)). 그래서 macOS의 신분증·계좌·토큰은 유니버설 자동완성 헬퍼와 브라우저 확장이 맡는다.

Vault의 텍스트 삽입: `autofill.provider-texts`가 칸 이름만 담은 목록(항목, 칸 id, 이름, 숨김 여부)을 주고, 사용자가 항목과 칸을 고르면 `autofill.provider-text`(reveal)가 그 칸 값 하나만 넘긴다. 이름·주소·OTP 설정·파일·참조처럼 글자로 넣으면 뜻이 없는 칸은 목록에서 뺀다.

### 7.4.1 가입 폼 비밀번호 만들기와 저장 (iOS 26.2)

`performWithoutUserInteraction(generatePasswordsRequest:)`와 `prepareInterface(for: ASGeneratePasswordsRequest)`는 폼의 `passwordrules`, 확인 칸 규칙, Apple의 사이트 규칙(`passwordRulesFromQuirks`)을 받는다. Vault는 금고를 열지 않고 `vault-ffi`의 `generate_passwords`로 만든다. 규칙 순서는 폼 규칙, 확인 칸 규칙, Apple 사이트 규칙, Vault 사이트 규칙이다. 결과는 강력(`strong`), 특수문자 없는 것(`alphanumeric`, 사이트가 특수문자를 요구하면 빠짐), 단어 묶음(`passphrase`, 사이트 규칙이 없을 때만)이다.

저장은 `performWithoutUserInteractionIfPossible(savePasswordRequest:)`가 열린 금고에서 `autofill.save-login`으로 바로 하고, 잠겨 있으면 `userInteractionRequired`로 넘겨 `prepareInterface(for: ASSavePasswordRequest)`에서 Face ID 뒤에 저장한다. 같은 사이트·아이디 항목이 있으면 비밀번호만 바꾸고 옛 값은 필드 기록에 남는다. 시스템 API에는 카드·주소·신원을 형식 있게 넘기는 경로가 없어(추측) 웹폼은 브라우저 확장이 칸별로 채운다.

### 7.5 자격 증명 교환 (CXP)

FIDO Alliance 표준이다. CXP는 전송 절차, CXF는 데이터 형식이고 Apple, Google, Microsoft, 1Password, Bitwarden, Dashlane이 함께 만들었다. CXF v1.0은 2025-08 Proposed Standard, 2026-03 정오표([CXF v1.0](https://fidoalliance.org/specs/cx/cxf-v1.0-ps-20250814.html)).

CXF 항목 유형 17개: `basic-auth`, `passkey`, `totp`, `note`, `credit-card`, `address`, `person-name`, `drivers-license`, `passport`, `identity-document`, `api-key`, `ssh-key`, `wifi`, `file`, `custom-fields`, `generated-password`, `item-reference`. Vault의 항목 모델을 이 유형에 맞춰 변환을 단순하게 한다.

Apple 플랫폼 동작([Export](https://developer.apple.com/documentation/authenticationservices/ascredentialexportmanager), [Import](https://developer.apple.com/documentation/authenticationservices/ascredentialimportmanager)):

1. 내보내는 앱이 `requestExport(for:)`를 부르면 시스템 UI가 받을 앱을 고르게 한다.
2. `ExportOptions`로 형식 버전이 오고, 내보내는 앱은 `ASExportedCredentialData`를 만들어 `exportCredentials(_:)`에 넘긴다.
3. 시스템이 받는 앱을 `ASCredentialExchangeActivity`로 실행한다. 받는 앱은 `userInfo`의 토큰으로 `importCredentials(token:)`.
4. 파일은 디스크에 쓰이지 않고 두 앱의 신원은 OS가 확인한다.

구현: 확장 Info.plist에 `SupportsCredentialExchange`, `SupportedCredentialExchangeVersions = ["1.0"]`, 앱 Info.plist `NSUserActivityTypes`에 `ASCredentialExchangeActivityType`. 받은 데이터를 미리보기, 중복 처리 후 기기에서 암호화해 CloudKit으로 보낸다. iOS 26 초기에는 Apple 암호의 내보내기 목록에 서드파티 앱이 안 뜨는 버그가 있었고 26.4에서 고쳐졌다고 한다([포럼](https://developer.apple.com/forums/thread/819382)). Bitwarden이 iOS 26에서 구현해 참고할 수 있다([보도자료](https://www.businesswire.com/news/home/20250915119188/en)). Apple이 밝힌 CXP 범위는 비밀번호, 패스키, 인증 코드이고 Wi-Fi는 언급이 없다([9to5Mac](https://9to5mac.com/2025/06/13/ios-26-passkeys-password-transfer/)). macOS 26 암호 앱의 CXP 내보내기 여부는 확인하지 못했다.

변환은 `vault-core`가 맡는다(`import::cxf`). 받을 때는 `ASExportedCredentialData.accounts`를 CXF JSON(날짜는 1970년 기준 초)으로 인코딩해 코어에 넘기면 가져오기 초안이 되고, 파일 가져오기와 같은 미리보기·중복 합치기(`import.preview`, `import.apply`)를 탄다. CXF 모음(collection)은 경로를 `/`로 이은 태그가 된다. 내보낼 때는 코어가 휴지통 밖 항목 전부를 CXF 계정 하나로 만들고 앱이 `ASImportableAccount`로 디코딩해 넘긴다. 받을 앱을 고른 뒤에야 값을 만든다.

출처별 경로:

| 출처        | 권장 경로                                           | 패스키               | 그 밖                                                            |
| ----------- | --------------------------------------------------- | -------------------- | ---------------------------------------------------------------- |
| Apple 암호  | iPhone 암호 앱 ⋯ → 다른 앱으로 데이터 내보내기(CXP) | 옮겨짐               | Mac 암호 앱 파일 → 모든 암호를 파일로 내보내기(CSV)              |
| 1Password   | iOS 앱 설정 → 고급 → 내보내기 시작(CXP)             | 옮겨짐(모바일에서만) | 데스크톱 1PUX(압축 안의 JSON). 데스크톱 내보내기에는 패스키 없음 |
| Bitwarden   | CXP(iOS 26 앱)                                      | 옮겨짐               | JSON 내보내기                                                    |
| Dashlane 등 | CXP(지원 시)                                        | 옮겨짐               | CSV                                                              |
| 브라우저    | CSV                                                 | 안 옮겨짐            |                                                                  |

### 7.6 Wi-Fi

| 플랫폼     | 저장된 항목으로 연결                                                                                                                               | 기기의 Wi-Fi 암호 읽기                                          |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| iOS·iPadOS | `NEHotspotConfigurationManager.apply`, 사용자 승인 창, Hotspot Configuration 엔타이틀먼트                                                          | 불가([포럼](https://developer.apple.com/forums/thread/692709))  |
| watchOS    | 같은 API(watchOS 7부터)                                                                                                                            | 불가                                                            |
| macOS      | CoreWLAN `CWInterface.associate`. 암호가 시스템 키체인에 영구 저장되고 앱이 지울 수 없음([포럼](https://developer.apple.com/forums/thread/805392)) | `CWKeychainFindWiFiPassword`, 관리자 암호 입력창을 피할 수 없음 |

- 우리가 추가한 네트워크는 Vault를 지우면 함께 사라지므로 "한 번만 연결"을 기본으로 둔다.
- `getConfiguredSSIDs`는 Vault가 추가한 네트워크만 돌려준다.
- 금고 안에만 있는 항목은 누르기 전까지 자동 연결되지 않는다.
- Mac 일괄 가져오기: iCloud 키체인으로 iPhone의 Wi-Fi도 Mac에 있다. 목록은 `CWInterface.configuration().networkProfiles`이고, macOS 14부터 SSID를 읽으려면 위치 권한이 필요하다(앱 Info.plist `NSLocationUsageDescription`). 고른 네트워크만 `CWKeychainFindWiFiPassword(.system, …)`로 읽는다. 네트워크마다 관리자 암호를 묻는다(추측, 실기기 확인).
- 저장: 키체인에서 읽은 것과 `WIFI:` QR은 `item.wifi-import` 하나로 들어간다. 같은 SSID의 Wi-Fi 항목이 있으면 그 항목의 암호, 보안 방식, 숨김 여부만 고치고 장소와 메모는 그대로 둔다. 공유용 QR 문자열은 `item.wifi-qr`(reveal)가 만든다.
- iPhone: Apple 암호 앱의 '네트워크 QR 코드 보기'를 스캔([MacRumors](https://www.macrumors.com/how-to/share-wi-fi-passwords-with-qr-code-ios)). 같은 형식의 QR을 Vault가 만들어 공유한다.

### 7.7 macOS 유니버설 자동완성의 플랫폼 조건

| 계층              | 동작 범위                                            | 필요한 것                       |
| ----------------- | ---------------------------------------------------- | ------------------------------- |
| 시스템 자동완성   | Safari, content type을 지정한 네이티브 앱, 패스키 창 | 7.1 확장 + 사용자 설정          |
| 유니버설 자동완성 | 모든 앱, 관리자 암호 창, 터미널 `sudo`               | 전역 단축키 + 다른 앱 제어 권한 |

macOS 27.3([9to5Mac](https://9to5mac.com/2026/11/16/macos-27-3-includes-new-privacy-controls-for-full-disk-access-and-more/))은 통합 권한을 '손쉬운 사용'(보조 기술 전용, 엔타이틀먼트 심사)과 'System and App Protection Override'(다른 앱 제어)로 나눈다. 사용자는 제어할 앱을 골라 허용하고, 제어 중일 때 메뉴 막대에 표시가 뜬다. 2026-12-17 기준 RC 단계다. 다른 앱의 필드를 읽고 쓰는 헬퍼는 App Sandbox를 끈다. 필드 탐지는 AX 트리의 역할·속성으로, 입력은 값 설정·키 입력·붙여넣기로 한다([product.md 4.2](product.md#42-맥-유니버설-자동완성-단축키)). 1Password의 동작은 [지원 문서](https://support.1password.com/mac-universal-autofill/) 참고.

### 7.8 watchOS

Credential Provider가 없고, `ASAuthorizationPlatformPublicKeyCredentialProvider`도 watchOS를 지원하지 않는다([문서](https://developer.apple.com/documentation/authenticationservices/asauthorizationplatformpublickeycredentialprovider)). 워치 로그인 칸은 iPhone의 Continuity Keyboard가 처리하는데, iPhone에 켠 서드파티 제공자가 제안되는지는 문서에 없다(추측: 실기기 확인, [문서](https://developer.apple.com/documentation/watchos-apps/authenticating-users-on-apple-watch)). 워치 앱은 TOTP 계산, 즐겨찾기 보기, Wi-Fi 접속, 승인만 한다. 워치는 VaultCore를 링크하지 않고 `apple/Packages/WatchLink`(묶음 형식, CryptoKit HMAC으로 TOTP, 키체인 저장, WatchConnectivity)만 쓴다. 묶음은 `updateApplicationContext`로 보내 마지막 것만 남고, 워치의 답은 `sendMessage`로 간다.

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

일정을 가장 크게 흔들 위험은 CKSyncEngine 위의 병합과 키 계층(한 번 정하면 바꾸기 어렵다)과, 문서가 얇은 CXP다. 셋 다 일찍 손대서 막히는 지점을 먼저 확인한다. 키 계층과 레코드 형식은 버전 바이트를 두어 나중에 옮길 길을 남긴다.

확인할 추측: 동기화 키체인 항목에 생체 인증 접근 제어를 못 거는지, 자동완성 확장에서 CloudKit을 직접 쓰지 않아도 되는지, CloudKit 푸시 지연, CloudKit JS 공개 DB로 일회용 링크가 되는지, 금고 키 교체 시간, 워치 자동완성 API 부재, 시스템 자동완성에 의미 기반 필드가 없음, macOS 텍스트 삽입 미지원, Chrome에서 시스템 패스키 제공자 동작, Mac Wi-Fi 일괄 가져오기의 관리자 암호 횟수.

## 출처

2026-12-17 열람.

- 1Password: [보안 백서](https://1passwordstatic.com/files/security/1password-white-paper.pdf)(2SKD, Secret Key, 금고 키, Emergency Kit), [Universal Autofill](https://support.1password.com/mac-universal-autofill/), [2026년 5월 공지](https://www.1password.community/announcements-52/may-2026-at-1password-native-macos-autofill-a-new-developer-site-and-more-24666)
- Bitwarden: [보안 백서](https://bitwarden.com/help/bitwarden-security-white-paper/), [KDF](https://bitwarden.com/help/kdf-algorithms/), [클라이언트 암호 구조](https://www.mintlify.com/bitwarden/clients/guide/cryptography), [CXP 블로그](https://bitwarden.com/blog/security-vendors-join-forces-to-make-passkeys-more-portable-for-everyone/)
- CloudKit: [CKSyncEngine](https://developer.apple.com/documentation/cloudkit/cksyncengine), [encryptedValues](https://developer.apple.com/documentation/cloudkit/ckrecord/encryptedvalues), [Apple Platform Security: CloudKit 종단 암호화](https://support.apple.com/guide/security/sec3cac31735/web), [키체인 동기화 kSecAttrSynchronizable](https://developer.apple.com/documentation/security/ksecattrsynchronizable)
- CRDT: Zawirski 외, [Eventually Consistent Register Revisited](https://arxiv.org/abs/1511.05010), Kulkarni 외, [Logical Physical Clocks (HLC)](https://cse.buffalo.edu/tech-reports/2014-04.pdf), Shapiro 외, [A comprehensive study of CRDTs](https://inria.hal.science/inria-00555588)
- 암호: [RFC 9180 HPKE](https://www.rfc-editor.org/rfc/rfc9180), [XChaCha20-Poly1305 초안](https://datatracker.ietf.org/doc/html/draft-irtf-cfrg-xchacha), [RustCrypto AEADs](https://github.com/RustCrypto/AEADs)
- Apple: [AuthenticationServices updates](https://developer.apple.com/documentation/updates/authenticationservices), [WWDC25 세션 279](https://developer.apple.com/videos/play/wwdc2025/279/), [NEHotspotConfigurationManager](https://developer.apple.com/documentation/networkextension/nehotspotconfigurationmanager)
- FIDO: [CXF v1.0](https://fidoalliance.org/specs/cx/cxf-v1.0-ps-20250814.html)
