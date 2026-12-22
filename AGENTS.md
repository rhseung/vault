# AGENTS.md

이 저장소에서 일하는 AI 에이전트(Claude Code, Codex 등)를 위한 안내다. 사람용 소개는 [README.md](README.md).

## 먼저 읽을 문서

| 문서                                                   | 언제 읽나                                                                                                                                    |
| ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| [docs/product.md](docs/product.md)                     | 기능, 아이템·필드 모델, 자동완성 동작, 플랫폼별 화면, 우선순위, 디자인 확정 사항                                                             |
| [docs/architecture.md](docs/architecture.md)           | 키 설계, 새 기기 복구, CloudKit 동기화와 충돌 병합, 데이터 모델, `vault-core`, Apple API 제약(자격 증명 제공자, 패스키, CXP, Wi-Fi, watchOS) |
| [docs/developer-secrets.md](docs/developer-secrets.md) | CLI `vault`, `vault.toml`, 에이전트 grant·MCP·프록시, 플러그인                                                                               |
| [docs/release.md](docs/release.md)                     | TestFlight, 공증, Sparkle 자동 배포와 처음 한 번 하는 설정                                                                                   |

작업과 관련된 절만 읽어도 된다. 문서와 코드가 다르면 코드를 문서에 맞추거나, 결정이 바뀐 것이면 같은 PR에서 문서를 고친다.

## 바뀌지 않는 결정

- 이름은 Vault, CLI는 `vault`, 참조는 `vault://<금고>/<아이템>/<필드>`.
- 동기화는 CloudKit 개인 DB로 한다. 자체 서버는 없다. CloudKit `encryptedValues`에 기대지 않고 `vault-core`가 암호화한 바이트만 올린다.
- 마스터 비밀번호는 없다. 루트 키는 iCloud 키체인으로 옮기고, 최후 수단은 복구 키트다. 키 계층은 [architecture.md 3·4절](docs/architecture.md#3-암호화-키-설계)을 따른다.
- 같은 항목의 동시 수정은 필드 단위 LWW + HLC로 합치고, 진 값은 버리지 않고 필드 기록에 남긴다.
- 브라우저 확장은 맥 앱을 거쳐서만 값을 받는다. 확장 안에 키를 두지 않는다.
- 암호 기본 연산(XChaCha20-Poly1305, HKDF, HPKE, X25519, Ed25519, Argon2, P-256)을 직접 구현하지 않는다. RustCrypto 계열 등 검증된 라이브러리만 쓴다.
- Bitwarden `sdk-internal`·클라이언트를 비롯한 GPL 코드를 링크하거나 복사하지 않는다. 설계 참고로 읽기만 한다. 이 저장소는 MIT다.
- fnox와 호환하거나 fnox에서 가져오는 기능을 만들지 않는다. fnox 코드는 설계 참고만 한다.
- 에이전트는 값을 보지 않는다. grant 범위 안에서는 생체 인증 없이 `run`·`proxy`로 쓰고, 값을 돌려주는 경로는 기본으로 꺼 둔다.
- 범위를 줄이지 않는다. 문서의 기능은 전부 만든다. "MVP", "나중에 뺄 수도" 같은 축소 제안을 하지 않는다. 우선순위는 순서일 뿐이다.
- 최소 OS는 iOS·iPadOS·macOS·watchOS 26.

## 보안 규칙

- 실제 시크릿, 개인정보, 실제 계정 데이터를 커밋하지 않는다. 테스트는 CloudKit 개발 환경, 테스트 전용 Apple 계정, 가짜 값만 쓴다.
- 값이 로그, 오류 메시지, 패닉 메시지, 테스트 스냅샷에 들어가지 않게 한다. 시크릿 타입은 `Debug`·`Display`에서 가린다.
- 메모리의 키와 평문은 쓰고 나면 지운다(`zeroize`).
- `.env`, 키 파일을 읽거나 출력하지 않는다.

## 디자인 규칙

UI를 만들 때는 [product.md 9절](docs/product.md#9-디자인)과 [디자인 캔버스](https://claude.ai/artifact/J36afPfkE86EpWtLzBwGwG)를 따른다. 특히 아래는 하지 않는다.

- 설명용 회색 문장("이름, 생년월일, 휴대폰 3칸을 채웁니다" 같은 것)
- 가운뎃점(·)이나 하이픈으로 이어 붙인 라벨
- 배지 남발, 상태를 따로 행으로 보여주기, 필요 없는 장식(로그인 카드의 강도 막대)
- Menlo, SF Mono. 숫자는 SF Pro 고정 폭 숫자, 고정폭 글꼴은 env 키·명령어에만
- 강조색은 제이드(`#1F7A63`, 다크 `#3FC49A`)

화면을 만들거나 고치면 빈 상태, 아주 긴 값, 최소 창 크기에서도 확인한다. 맥 항목 화면은 `StressTests`가 이 상태들을 실제 뷰로 찍고 여백을 검사한다. 세로 스크롤은 `ScrollView` 대신 VaultUI의 `PaneScroll`을 쓴다(SwiftLint가 막는다).

## 저장소 규칙

### 폴더 구조

```text
catalog/                        언어와 무관한 원본 데이터. 파일 하나 = 등록 하나
  item-types/<타입>.toml         섹션, 필드, 필드 종류, 채울 종류, CXF 매핑, 아이콘
  fill-kinds/                   채울 종류별 키워드(ko, en). 키는 HTML autocomplete 토큰
  plugins/<도구>.toml            CLI 플러그인
  password-rules/               Apple password-manager-resources 사본
  secret-rules/                 평문 시크릿 탐지 규칙(vault scan)
  korea/                        은행 기관 코드, 면허 지역 코드
  design/tokens.toml            색, 간격, 모서리 → Swift와 CSS로 생성
crates/                         Rust 워크스페이스
  core/                         vault-core. IO 없음
    src/model/                  레코드(Item, Secret), 효과(Effect), 상태(State)
    src/crypto/                 암호문 형식, AEAD, 키. 난수는 호출자가 넘긴다
    src/registry/               레지스트리 틀: op, 필드 종류, 채울 종류, 아이템 타입, 주소, 정책, 승인
    src/wire/                   데몬 요청·응답
    src/<영역>/<동작>.rs         #[action]·#[query] 하나 = 파일 하나
  macros/                       #[action], #[query]
  autofill/                     IO 없음: 입력란 분류, 매칭, 비밀번호 정책, 생성기
  import/src/formats/<형식>.rs   가져오기 형식 하나 = 파일 하나
  daemon/                       vaultd: 효과 해석기, 소켓, grant, 감사 기록
  cli/                          레지스트리에서 만든 vault 명령과 MCP 서버(vault mcp)
  native-host/                  브라우저 네이티브 메시징 ↔ vaultd
  ffi/                          UniFFI(Swift). unsafe는 여기만. 결과물은 VaultKit의 Frameworks/, Sources/VaultCore/generated/ (커밋 안 함)
  wasm/                         확장용 autofill
  xtask/                        생성기(cargo xtask gen): TS 레지스트리 타입, 디자인 토큰
apple/
  project.yml                   XcodeGen. .xcodeproj는 커밋하지 않는다
  CloudKit/schema.ckdb          CloudKit 레코드 타입. CloudKitSchema.swift와 같이 고친다
  Tools/                        배포용 Swift 스크립트
  Packages/VaultKit/            UI 없음: 코어 바인딩, 효과 해석기(CloudKit, 키체인, 클립보드), 잠금
  Packages/VaultUI/             디자인 시스템
  Packages/VaultFeatures/Sources/<영역>/   기능 하나 = 폴더 하나
  Packages/WatchLink/           아이폰과 워치가 주고받는 묶음, 워치의 TOTP와 키체인. VaultCore 없음
  Apps/Mac/ Apps/iOS/ Apps/Watch/          기능을 조립만 하는 껍데기
  Extensions/CredentialProvider/ Extensions/SafariWebExtension/ Extensions/Widgets/ Extensions/WatchWidgets/
  Helpers/AutofillHelper/       샌드박스 밖 유니버설 자동완성
extension/                      WXT + React
  src/entrypoints/              WXT 진입점. features를 모으기만 한다
  src/features/<영역>/feature.ts  기능 하나 = 폴더 하나
  src/platform/                 효과 해석기(브라우저 API, 네이티브 메시징)
  src/ui/                       React 컴포넌트
  src/generated/                cargo xtask gen 결과
  public/                       확장 아이콘(assets/brand 로고에서 만든 PNG)
sdk/                            앱 코드용 resolve("vault://..."): swift/ typescript/ python/
scripts/                        셸 스크립트
docs/                           설계 문서. 레지스트리 규칙은 docs/registries.md
assets/                         로고 원본
```

영역 이름은 한 표를 쓴다. `crates/core/src/<영역>`, `VaultFeatures/Sources/<영역>`, `extension/src/features/<영역>`, `area/*` 라벨이 같은 이름이다.

의존성은 안쪽으로만 간다. 거꾸로 쓰면 빌드가 깨지도록 Cargo·SPM 타깃 의존성으로 막는다.

- Rust: cli, daemon, native-host → core. wasm, cli, ffi → autofill → core(비밀번호 생성기는 autofill에 있다. ffi는 iOS 가입 폼 비밀번호 생성에 쓴다). cli, ffi → import → core(맥 앱이 다른 관리자의 내보내기 파일을 읽는다). core 안에서는 영역 → registry → model, crypto.
- Swift: Apps → VaultFeatures → VaultUI, VaultKit → ffi → core. 기능 폴더끼리는 서로 import하지 않는다. 워치 앱과 워치 위젯은 WatchLink, VaultUI만 쓴다.
- 확장: entrypoints → features → platform, ui, generated. 기능 폴더끼리는 서로 import하지 않는다.

core와 autofill은 IO를 하지 않는다(`clippy.toml`의 `disallowed-methods`). 시각, 난수, 호출자는 `Env`로 받고, 효과는 daemon, VaultKit, 확장 platform이 실행한다.

### 도구와 명령

도구 판은 `mise.toml`(Rust는 `rust-toolchain.toml`)에 고정한다. 처음에는 `mise run setup`으로 도구, JS 의존성, git 훅을 깐다.

| 명령                 | 하는 일                                                                                        |
| -------------------- | ---------------------------------------------------------------------------------------------- |
| `mise run fmt`       | rustfmt, oxfmt(TS·JSON·Markdown·YAML·TOML), swift-format으로 고친다                            |
| `mise run gen`       | `cargo xtask gen`: 레지스트리에서 TS 타입, 토큰에서 Swift·CSS를 만든다                         |
| `mise run vaultcore` | `scripts/build-vaultcore`: `vault-ffi`를 XCFramework와 Swift 바인딩으로 만든다(맥에서만)       |
| `mise run safari`    | 맥 앱이 담는 Safari 확장 묶음(`extension/.output/safari-mv3`)을 만든다. 맥 앱 빌드 전에 돌린다 |
| `mise run lint`      | 형식 검사, clippy(`-D warnings`), oxlint, tsc, swift-format lint, SwiftLint, shellcheck        |
| `mise run test`      | `cargo test`, `swift test`                                                                     |
| `mise run deny`      | cargo-deny로 GPL 의존성, 보안 권고, crates.io 밖 출처를 막는다                                 |
| `mise run check`     | CI가 하는 것 전부                                                                              |

- Rust: 워크스페이스 린트(`Cargo.toml`)는 clippy pedantic에 `unwrap`·`expect`·`panic`·`print!`을 경고로 둔다. `unsafe`는 `vault-ffi` 밖에서 금지다. 형식은 `cargo fmt` 대신 `scripts/rustfmt`로 맞춘다. build.rs가 `#[path]`로 붙이는 영역 파일을 `cargo fmt`가 찾지 못하기 때문이다.
- TypeScript: oxlint(`.oxlintrc.json`) + oxfmt(`.oxfmtrc.json`). Cloudflare `agents`·`workers-sdk` 설정을 참고했다. oxfmt는 0.x라 판을 고정한다.
- Swift: swift-format(`.swift-format`, 140열) + SwiftLint(`.swiftlint.yml`, 레이아웃 규칙은 끔). Folio와 같다.
- lefthook이 커밋 전에 바뀐 언어의 포매터를 돌려 다시 스테이징하고 린터를 돌린다.
- 주석은 코드만 읽어서는 알 수 없는 이유(제약, 우회, 보안상 선택)가 있을 때만 쓴다. 무엇을 하는지 설명하는 주석, 문서를 가리키기만 하는 주석, 파일 머리 소개 주석은 쓰지 않는다.

### CI

`.github/workflows/ci.yml`의 작업은 `rust`, `web`, `apple` 셋이고, 이 셋과 `patch notes`가 main 룰셋의 필수 검사다. PR이 닿지 않는 작업은 `.github/check-paths.yml`로 건너뛰며 건너뛴 작업은 성공으로 친다. main push는 전부 돌린다. 작업 이름을 바꾸면 룰셋의 필수 검사도 같이 바꾼다.

- `rust`: fmt, 생성 파일 최신 여부, clippy, test, WASM 빌드, cargo-deny, shellcheck (Linux)
- `web`: oxfmt, oxlint, tsc (Linux)
- `apple`: swift-format, SwiftLint, 패키지 셋의 `swift test`, `xcodegen generate` (`macos-26`)
- `patch notes`: 코드(`crates/`, `apple/`, `extension/`)를 바꾼 PR은 패치 노트가 있거나 `no-patch-notes` 라벨이 있어야 한다
- `claude review`(`.github/workflows/review.yml`): PR을 열거나 푸시할 때마다 Claude가 버그, 보안, 이 문서의 규칙 위반을 줄 댓글로 단다. 최신 커밋에서 이 검사가 성공이면 approve, 실패면 남은 지적이 있거나 리뷰가 돌지 못한 것이다. 판정 이유는 작업 로그의 `verdict` 단계에 있다. 건너뛴 검사는 approve가 아니다. 룰셋의 필수 검사는 아니고 룰셋 승인 수는 0이다. 토큰은 저장소 시크릿 `CLAUDE_CODE_OAUTH_TOKEN`이고, 드래프트, 포크, Dependabot PR은 건너뛴다.

앱 배포는 `.github/workflows/release.yml`이 main push마다 한다([docs/release.md](docs/release.md)). `apple/project.yml`이나 배포 스크립트를 바꾼 PR에서는 서명 없이 배포 구성으로 빌드만 해 본다.

### 커밋과 PR

- main에 직접 푸시하지 않는다. 브랜치(`feat/...`, `fix/...`, `chore/...`, `docs/...`)에서 PR을 열고 스쿼시 머지한다.
- 머지는 최신 커밋에서 필수 검사와 `claude review`가 모두 성공(approve)한 PR만 한다. 저장소 주인이 이 조건의 머지를 허용해 두었다. 지적은 고쳐서 푸시하거나, 고치지 않는 이유를 그 댓글에 답글로 달고 `claude review`를 다시 돌린다. 저장소 주인이 보류한 PR과 드래프트는 머지하지 않고, 자동 머지는 걸지 않는다. `claude review`가 건너뛴 PR은 저장소 주인에게 묻는다.
- 커밋과 PR 제목은 영어 Conventional 형식이다: `feat(core): derive master key`, `fix(extension): ...`, `docs: ...`, `chore: ...`. scope는 `area/*` 라벨 이름을 쓴다. PR 제목이 스쿼시 커밋 제목이 된다.
- 커밋 작성자는 저장소 주인(`Hyunseung Ryu <ryu@rhseung.me>`)이다. AI 공동 작성자 줄(`Co-Authored-By`)이나 세션 링크를 넣지 않는다.
- PR 본문은 한국어로 쓰고 `.github/pull_request_template.md`를 따른다. 이슈는 `Closes #N`으로 닫는다. 기능은 번호만 쓰지 않고 이름과 함께 쓴다("마스터 키 유도(#12)").
- 화면이 바뀌는 PR은 본문 `## 화면` 절에 라이트와 다크 스크린샷을 붙인다. VaultUI는 CI `apple` 작업이 `vaultui-snapshots` 아티팩트와 작업 로그(`snapshot-begin` 줄 뒤 base64)로 뽑고, 확장은 Playwright로 찍는다. 이미지는 `pr-screenshots` 브랜치의 `<PR 번호>/`에 올려 raw 링크로 건다.
- `## 패치 노트` 절에는 사용자에게 보이는 변화를 `- feat: ...`, `- fix: ...`, `- change: ...` 한 줄씩 쓴다. 없으면 `no-patch-notes` 라벨을 붙인다.

### main 룰셋

PR 필수(스쿼시만, 승인 0), 필수 검사 `rust`, `web`, `apple`, `patch notes` 통과, 강제 푸시·삭제 금지. 서명 커밋 규칙은 두지 않는다(클라우드 에이전트 커밋은 서명할 수 없고, 스쿼시 머지 커밋은 GitHub가 서명한다). 저장소 관리자는 PR을 거쳐서만 우회할 수 있다. 룰셋 원본은 `.github/rulesets/main.json`이고, 고치면 GitHub 설정의 Rulesets에서 같은 JSON을 다시 가져온다.

### 이슈와 Projects

- 기능 하나 = 이슈 하나. 여러 이슈를 묶는 상위 이슈에는 `epic` 라벨을 달고 하위 이슈로 연결한다. 마일스톤은 쓰지 않는다.
- 라벨: 영역은 `area/*` 하나 이상, 그 밖에 `epic`, `decision`(사용자가 정해야 진행), `research`(구현 전 조사), `bug`, `no-patch-notes`.
- 이슈 본문에는 `## 정한 것`과 `## 정할 것` 절을 둔다. 사용자와 새로 정한 동작은 그 이슈 본문에 적는다.
- GitHub Projects 필드: Status(Backlog, Ready, In progress, Blocked, Done), Priority(P0~P3), Size(XS~XL), Order(product.md 8절의 1·2·3순위). Order는 만드는 순서일 뿐 범위를 줄이는 표시가 아니다.
