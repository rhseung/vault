# AGENTS.md

이 저장소에서 일하는 AI 에이전트(Claude Code, Codex 등)를 위한 안내다. 사람용 소개는 [README.md](README.md).

## 먼저 읽을 문서

| 문서                                                   | 언제 읽나                                                                                                                                    |
| ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| [docs/product.md](docs/product.md)                     | 기능, 아이템·필드 모델, 자동완성 동작, 플랫폼별 화면, 우선순위, 디자인 확정 사항                                                             |
| [docs/architecture.md](docs/architecture.md)           | 키 설계, 새 기기 복구, CloudKit 동기화와 충돌 병합, 데이터 모델, `vault-core`, Apple API 제약(자격 증명 제공자, 패스키, CXP, Wi-Fi, watchOS) |
| [docs/developer-secrets.md](docs/developer-secrets.md) | CLI `vault`, `vault.toml`, 에이전트 grant·MCP·프록시, 플러그인                                                                               |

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

## 저장소 규칙

### 폴더 구조

```text
crates/      Rust 워크스페이스
  core/      vault-core: 키 유도, 암호문, 동기화, 아이템 모델, TOTP, 패스키
  daemon/    vaultd: 잠금 해제된 키를 들고 로컬 소켓으로 요청을 받는 데몬
  cli/       vault CLI
  ffi/       UniFFI 바인딩(Swift용)
  wasm/      브라우저 확장용 WASM 빌드
apple/       Swift. VaultKit 패키지와 앱(macOS, iOS, iPadOS, watchOS), 확장들
extension/   브라우저 확장(TypeScript, WebExtension)
scripts/     셸 스크립트(swift-format 실행, 패치 노트 검사)
docs/        설계 문서
assets/      로고 원본
```

### 도구와 명령

도구 판은 `mise.toml`(Rust는 `rust-toolchain.toml`)에 고정한다. 처음에는 `mise run setup`으로 도구, JS 의존성, git 훅을 깐다.

| 명령             | 하는 일                                                                                 |
| ---------------- | --------------------------------------------------------------------------------------- |
| `mise run fmt`   | rustfmt, oxfmt(TS·JSON·Markdown·YAML·TOML), swift-format으로 고친다                     |
| `mise run lint`  | 형식 검사, clippy(`-D warnings`), oxlint, tsc, swift-format lint, SwiftLint, shellcheck |
| `mise run test`  | `cargo test`, `swift test`                                                              |
| `mise run deny`  | cargo-deny로 GPL 의존성, 보안 권고, crates.io 밖 출처를 막는다                          |
| `mise run check` | CI가 하는 것 전부                                                                       |

- Rust: 워크스페이스 린트(`Cargo.toml`)는 clippy pedantic에 `unwrap`·`expect`·`panic`·`print!`을 경고로 둔다. `unsafe`는 `vault-ffi` 밖에서 금지다.
- TypeScript: oxlint(`.oxlintrc.json`) + oxfmt(`.oxfmtrc.json`). Cloudflare `agents`·`workers-sdk` 설정을 참고했다. oxfmt는 0.x라 판을 고정한다.
- Swift: swift-format(`.swift-format`, 140열) + SwiftLint(`.swiftlint.yml`, 레이아웃 규칙은 끔). Folio와 같다.
- lefthook이 커밋 전에 바뀐 언어의 포매터를 돌려 다시 스테이징하고 린터를 돌린다.
- 주석은 코드만 읽어서는 알 수 없는 이유(제약, 우회, 보안상 선택)가 있을 때만 쓴다. 무엇을 하는지 설명하는 주석, 문서를 가리키기만 하는 주석, 파일 머리 소개 주석은 쓰지 않는다.

### CI

`.github/workflows/ci.yml`의 작업은 `rust`, `web`, `apple` 셋이고, 이 셋과 `patch notes`가 main 룰셋의 필수 검사다. PR이 닿지 않는 작업은 `.github/check-paths.yml`로 건너뛰며 건너뛴 작업은 성공으로 친다. main push는 전부 돌린다. 작업 이름을 바꾸면 룰셋의 필수 검사도 같이 바꾼다.

- `rust`: fmt, clippy, test, WASM 빌드, cargo-deny, shellcheck (Linux)
- `web`: oxfmt, oxlint, tsc (Linux)
- `apple`: swift-format, SwiftLint, `swift test` (`macos-26`)
- `patch notes`: 코드(`crates/`, `apple/`, `extension/`)를 바꾼 PR은 패치 노트가 있거나 `no-patch-notes` 라벨이 있어야 한다
- 리뷰 봇은 GitHub Copilot 자동 리뷰다. 리뷰 지침은 `.github/copilot-instructions.md`에 둔다. Copilot 리뷰는 승인으로 세지 않으므로 룰셋 승인 수는 0이다.

### 커밋과 PR

- main에 직접 푸시하지 않는다. 브랜치(`feat/...`, `fix/...`, `chore/...`, `docs/...`)에서 PR을 열고 스쿼시 머지한다. 자동 머지를 걸어 둔다.
- 커밋과 PR 제목은 영어 Conventional 형식이다: `feat(core): derive master key`, `fix(extension): ...`, `docs: ...`, `chore: ...`. scope는 `area/*` 라벨 이름을 쓴다. PR 제목이 스쿼시 커밋 제목이 된다.
- 커밋 작성자는 저장소 주인(`Hyunseung Ryu <ryu@rhseung.me>`)이다. AI 공동 작성자 줄(`Co-Authored-By`)이나 세션 링크를 넣지 않는다.
- PR 본문은 한국어로 쓰고 `.github/pull_request_template.md`를 따른다. 이슈는 `Closes #N`으로 닫는다. 기능은 번호만 쓰지 않고 이름과 함께 쓴다("마스터 키 유도(#12)").
- `## 패치 노트` 절에는 사용자에게 보이는 변화를 `- feat: ...`, `- fix: ...`, `- change: ...` 한 줄씩 쓴다. 없으면 `no-patch-notes` 라벨을 붙인다.

### main 룰셋

PR 필수(스쿼시만, 승인 0. Copilot 자동 리뷰는 코멘트만 남긴다), 필수 검사 `rust`, `web`, `apple`, `patch notes` 통과, 강제 푸시·삭제 금지. 서명 커밋 규칙은 두지 않는다(클라우드 에이전트 커밋은 서명할 수 없고, 스쿼시 머지 커밋은 GitHub가 서명한다). 저장소 관리자는 PR을 거쳐서만 우회할 수 있다. 룰셋 원본은 `.github/rulesets/main.json`이고, 고치면 GitHub 설정의 Rulesets에서 같은 JSON을 다시 가져온다.

### 이슈와 Projects

- 기능 하나 = 이슈 하나. 여러 이슈를 묶는 상위 이슈에는 `epic` 라벨을 달고 하위 이슈로 연결한다. 마일스톤은 쓰지 않는다.
- 라벨: 영역은 `area/*` 하나 이상, 그 밖에 `epic`, `decision`(사용자가 정해야 진행), `research`(구현 전 조사), `bug`, `no-patch-notes`.
- 이슈 본문에는 `## 정한 것`과 `## 정할 것` 절을 둔다. 사용자와 새로 정한 동작은 그 이슈 본문에 적는다.
- GitHub Projects 필드: Status(Backlog, Ready, In progress, Blocked, Done), Priority(P0~P3), Size(XS~XL), Order(product.md 8절의 1·2·3순위). Order는 만드는 순서일 뿐 범위를 줄이는 표시가 아니다.
