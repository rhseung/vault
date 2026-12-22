# 레지스트리

한 번 선언하고 여러 곳이 읽는 것을 레지스트리라고 부른다. 선언 하나는 파일 하나이고, 파일을 추가하는 것으로 등록이 끝난다. 목록 파일이나 `mod.rs`를 손으로 고치지 않는다.

레지스트리의 틀(타입, 매크로, 등록 방식)은 그 레지스트리를 쓰는 가장 낮은 층에 두고, 선언은 영역 폴더나 `catalog/`에 둔다. 새 레지스트리는 첫 소비자 두세 개와 함께 만든다.

## 목록

| 레지스트리  | 선언                                                         | 등록하는 곳                     | 읽는 곳                                              |
| ----------- | ------------------------------------------------------------ | ------------------------------- | ---------------------------------------------------- |
| 동작(op)    | `crates/core/src/<영역>/<동작>.rs`의 `#[action]`, `#[query]` | `crates/core/build.rs`          | CLI 명령, MCP 도구, `vault schema`, 데몬, TS 타입    |
| 아이템 타입 | `catalog/item-types/<타입>.toml`                             | `crates/core/build.rs`          | 동작의 입력 검사, `vault schema`, TS 타입, 편집 화면 |
| 필드 종류   | `FieldKind` (`crates/core/src/registry/field_kind.rs`)       | 열거형                          | 아이템 타입, 숨김 여부, 병합 규칙                    |
| 채울 종류   | `catalog/fill-kinds/*.toml`                                  | `crates/core/build.rs`          | autofill 분류기, 확장, 아이템 타입의 `fill`          |
| 가져오기    | `crates/import/src/formats/<형식>.rs`의 `FORMAT`             | `crates/import/build.rs`        | 가져오기 화면, `vault import`                        |
| 폼 휴리스틱 | `crates/autofill/src/heuristics/<이름>.rs`의 `HEURISTIC`     | `crates/autofill/build.rs`      | `analyze`(확장, 맥, iOS)                             |
| 사이트 파일 | `catalog/sites/<도메인>.toml`                                | `crates/autofill/build.rs`      | `analyze`                                            |
| 시크릿 규칙 | `catalog/secret-rules/<규칙>.toml`                           | `crates/cli/build.rs`           | `vault scan`, Claude Code 훅                         |
| 폼 스냅숏   | `crates/autofill/tests/forms/<이름>.json`                    | 테스트가 폴더를 읽는다          | 회귀 테스트                                          |
| 주소        | `vault://<금고>/<아이템>/<필드>` (`Address`)                 | 파서 하나                       | CLI, `vault.toml`, 딥 링크, MCP                      |
| 접근        | `#[action(access = ...)]`의 `read`·`write`·`reveal`          | `OpSpec::run`                   | 에이전트 승인, 거부                                  |
| 승인 요청   | `ApprovalRequest`                                            | `OpSpec::run`이 만든다          | 맥 패널, 아이폰, 워치                                |
| Swift 기능  | `apple/Packages/VaultFeatures/Sources/<영역>/`               | `Package.swift`가 폴더를 읽는다 | 앱 타깃                                              |
| 확장 기능   | `extension/src/features/<영역>/feature.ts`                   | `import.meta.glob`              | 확장 진입점                                          |
| 디자인 토큰 | `catalog/design/tokens.toml`                                 | `cargo xtask gen`               | VaultUI, 확장 CSS                                    |

## 연결

- 아이템 타입은 필드마다 필드 종류와 채울 종류를 고른다. 필드 종류가 숨김 여부와 병합 규칙을 정하므로, 타입 파일 하나를 추가하면 화면, 동기화, 자동완성이 함께 따라온다. 없는 채울 종류를 쓰면 빌드가 실패한다.
- 아이템 타입 파일은 `cxf`에 쓰는 CXF 자격 증명 유형을 적고, 필드마다 `cxf = "<유형>.<멤버>"`로 CXF 자리를 정한다(`scope.urls`, 통째로 옮기는 `totp`와 `passkey` 포함). 자리가 없는 필드는 내보낼 때 `custom-fields`로 가고, `vault` 확장에 원래 타입을 적어 Vault로 돌아올 때 같은 타입이 된다. `section`은 같은 파일의 `[[sections]]`에서 고른다.
- 동작은 `access`를 선언한다. 에이전트가 부르면 `write`는 승인 요청이 되고, `reveal`은 거부된다. 승인되면 같은 동작이 실행된다.
- CLI 명령, MCP 도구, `vault schema`, TS 타입은 동작 선언에서 만든다. `writeOnly` 값(`Secret`)은 CLI 플래그가 되지 않고 stdin JSON으로만 받는다.

## 동작 쓰기

```rust
#[action(id = "item.create", summary = "Create an item", access = "write")]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    // 효과만 돌려준다. 파일, 네트워크, 시계, 난수를 직접 쓰지 않는다.
}
```

- 동작은 `(상태, 입력, Env) → 효과 + 출력`인 순수 함수다. 읽기(`#[query]`)는 효과 없이 출력만 돌려준다.
- `id`는 `<영역>.<동작>`이고 CLI에서는 `vault <영역> <동작>`, MCP에서는 `<영역>_<동작>`이 된다.
- 입력과 출력 타입은 `serde`와 `schemars`를 붙인다. 오류 문구에 입력 값을 넣지 않는다.
- 영역 폴더의 다른 파일(공용 타입 등)도 모듈이 되지만, `#[action(`·`#[query(`가 있는 파일만 레지스트리에 오른다.

## 사이트 파일 쓰기

값은 세 가지로 쓴다. `"값"`은 대소문자를 가리지 않고 같을 때, `"값*"`은 앞부분이 같을 때, `"re:식"`은 정규식(대소문자 무시, `^`·`$`는 직접 쓴다)에 맞을 때다. 정규식이 틀리면 테스트가 실패한다.

```toml
hosts = ["example.co.kr"] # 하위 도메인 포함. "re:^(www|m)\\.example\\.co\\.kr$"도 된다
paths = ["/member/join*"] # 비우면 사이트 전체

[[fields]]
# 칸 고르기: id, name, label, placeholder, aria_label, autocomplete, type, class(낱말 하나), index(몇 번째 칸, 0부터), maxlength
# 적은 것이 모두 맞아야 한다
name = "re:^hp_?[23]$"
kind = "tel" # 채울 종류. 없는 종류면 테스트가 실패한다

[[fields]]
id = "pwd"
keypad = true # 보안 키패드 칸: 채우지 않고 보기 전용
never = true
```

CSS 선택자는 DOM이 있는 확장 쪽에서만 볼 수 있어 아직 없다. 확장 채우기를 붙일 때 확장이 선택자를 칸 번호로 바꿔 넘기는 방식으로 더한다. 사이트 파일로도 안 되는 경우는 휴리스틱 파일에서 Rust로 자유롭게 짠다.
