# AGENTS.md

이 저장소에서 일하는 AI 에이전트(Claude Code, Codex 등)를 위한 안내다. 사람용 소개는 [README.md](README.md).

## 먼저 읽을 문서

| 문서 | 언제 읽나 |
|---|---|
| [docs/product.md](docs/product.md) | 기능, 아이템·필드 모델, 자동완성 동작, 플랫폼별 화면, 우선순위, 디자인 확정 사항 |
| [docs/architecture.md](docs/architecture.md) | Vaultwarden·Bitwarden 프로토콜, `vault-core`, 데이터 저장 방식, 서버, Apple API 제약(자격 증명 제공자, 패스키, CXP, Wi-Fi, watchOS) |
| [docs/developer-secrets.md](docs/developer-secrets.md) | CLI `vault`, `vault.toml`, 에이전트 grant·MCP·프록시, 플러그인 |

작업과 관련된 절만 읽어도 된다. 문서와 코드가 다르면 코드를 문서에 맞추거나, 결정이 바뀐 것이면 같은 PR에서 문서를 고친다.

## 바뀌지 않는 결정

- 이름은 Vault, CLI는 `vault`, 참조는 `vault://<금고>/<아이템>/<필드>`.
- 서버는 Vaultwarden 공식 이미지를 수정 없이 쓴다. 포크하지 않는다.
- 새 아이템 타입은 서버에 추가하지 않고 기존 Bitwarden 타입 + 암호화된 커스텀 필드 `vault.kind`로 구분한다.
- 암호 기본 연산(AES, HMAC, HKDF, PBKDF2, Argon2, RSA, P-256)을 직접 구현하지 않는다. RustCrypto 계열 등 검증된 라이브러리만 쓴다.
- Bitwarden `sdk-internal`과 GPL 코드를 링크하거나 복사하지 않는다. 읽고 동작을 맞추는 정답지로만 쓴다. 이 저장소는 MIT다.
- fnox와 호환하거나 fnox에서 가져오는 기능을 만들지 않는다. fnox 코드는 설계 참고만 한다.
- 에이전트는 값을 보지 않는다. grant 범위 안에서는 생체 인증 없이 `run`·`proxy`로 쓰고, 값을 돌려주는 경로는 기본으로 꺼 둔다.
- 범위를 줄이지 않는다. 문서의 기능은 전부 만든다. "MVP", "나중에 뺄 수도" 같은 축소 제안을 하지 않는다. 우선순위는 순서일 뿐이다.
- 최소 OS는 iOS·iPadOS·macOS·watchOS 26.

## 보안 규칙

- 실제 시크릿, 개인정보, 실제 계정 데이터를 커밋하지 않는다. 테스트는 테스트 전용 Vaultwarden 계정과 가짜 값만 쓴다.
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

린트·포매터, CI, PR·커밋 규칙, 이슈 라벨, 폴더 구조는 아직 정하는 중이다. 정해지면 이 절을 채운다. 그 전까지 제안 상태의 폴더 구조는 다음과 같다.

```
core/        Rust: vault-core, vaultd, CLI
apple/       SwiftUI 앱(macOS, iOS, iPadOS, watchOS)과 확장들
extension/   브라우저 확장(WebExtension, 코어 WASM)
server/      Vaultwarden 배포 설정과 사이드카
docs/        설계 문서
assets/      로고 원본
```
