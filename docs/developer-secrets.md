# Vault 개발자 시크릿과 에이전트

> CLI `vault`, 프로젝트 시크릿(`.env` 대체), AI 에이전트 연동, 플러그인을 정하는 문서다. 제품 전체는 [product.md](product.md), 코어·동기화·키 설계·Apple 플랫폼은 [architecture.md](architecture.md).

## 1. 목표와 원칙

**핵심 목표: 내가 한 번 권한을 주면, 그 뒤로 에이전트는 Touch ID나 Face ID 요청 없이 시크릿을 쓰되 값은 보지 못한다.** 권한(grant)은 프로젝트, 에이전트, 시크릿, 쓰는 방식, 기간으로 범위를 정하고 언제든 철회한다. 생체 인증은 grant를 만들거나 넓힐 때만 한다. 지금 가장 큰 병목은 에이전트가 시크릿을 쓸 때마다 사람이 생체 인증으로 불려 오는 것이다.

Vault는 fnox가 하는 일(커밋 가능한 프로젝트 시크릿 파일, 실행 시 주입, 에이전트용 MCP·프록시·lease)을 외부 도구에 기대지 않고 직접 구현한다. **fnox와 호환하거나 fnox에서 가져오는 기능은 만들지 않는다.** fnox 코드는 설계 참고용으로만 읽는다(8절). 차이는 시크릿 원본이 Vault 항목이라 모든 기기에 동기화되고, 승인이 맥 Touch ID와 아이폰·워치로 온다는 점이다.

원칙:

- **원본은 하나**: 값은 Vault 항목에만 있고, 프로젝트 파일에는 참조나 팀 공유용 암호문만 남는다. 값이 파일, 셸 기록, AI 모델 문맥에 남지 않는다.
- **에이전트는 기본적으로 값을 보지 않는다**: 실행(`run`)이나 프록시로만 쓰게 하고, 값을 직접 읽는 도구는 기본으로 꺼 둔다.
- **승인은 사람 기기에서**: grant를 만들 때와 범위 밖 요청이 왔을 때만 맥이나 아이폰·워치에서 승인한다.
- **저장소와 토큰 발급은 모듈**: provider와 lease를 같은 trait로 만들고 Lua 플러그인으로 넓힌다.

시크릿 참조: `vault://<금고>/<아이템>/<필드>`(예: `vault://dev/openai/token`). 이름 대신 ID도 받는다. 아이템은 ID를 먼저 찾고 없으면 제목을 대소문자 없이 찾으며, 같은 제목이 둘이면 오류다. 필드는 ID, 다음은 라벨로 찾고, 필드를 빼면 값이 있는 첫 숨김 필드다. `inject` 템플릿의 자리는 `{{ vault://... }}`다. `run`은 길이 4자 이상의 값과 그 base64, 16진수, URL 인코딩 꼴을 `<concealed by vault>`로 가린다. 참조는 비밀이 아니라서 `.env`, 설정 파일, 코드에 평문으로 커밋해도 된다. 1Password `op://`와 같은 발상이다.

## 2. 구성요소

```mermaid
flowchart TB
  subgraph Mac["개발 맥"]
    A[에이전트<br/>Claude Code, Codex] -- MCP stdio --> CLI
    T[내 터미널<br/>vault run, vault activate] --> CLI
    CLI["vault CLI · vault mcp · vault proxy run<br/>값을 갖지 않고 소켓으로 데몬에 요청만"]
    CLI -- Unix 소켓 --> D["vaultd 데몬 (Vault.app 안)<br/>잠금 해제된 키를 메모리에만<br/>정책 확인, 승인 시트, 주입 프록시, 감사 로그"]
  end
  D <--> VW[iCloud CloudKit<br/>암호문 원본, 모든 기기 동기화]
  D -- 승인 요청 --> P[iPhone · Watch<br/>맥이 잠겼을 때 승인, request_secret 입력]
  VW -. CloudKit 무음 푸시 .-> P
```

값을 아는 건 `vaultd` 하나뿐이다. CLI와 MCP 서버는 소켓으로 요청만 보내고, 데몬이 정책을 확인한 뒤 필요하면 승인을 받는다. 맥 앱이 꺼져 있으면 CLI가 데몬을 띄우고 Touch ID로 연다(마스터 비밀번호는 없다). 맥이 아닌 곳(Linux 서버, CI)은 CloudKit에 닿지 않으므로 `vault.toml`의 `sealed` 값을 age 개인키로 푼다(3절).

## 3. 프로젝트 시크릿: vault.toml

프로젝트 루트의 `vault.toml`을 git에 커밋한다. `.env` 파일은 디스크에서 없앤다. 값 하나는 세 가지 형태 중 하나다.

| 형태       | 파일에 남는 것     | 누가 풀 수 있나                            | 쓰는 곳                                            |
| ---------- | ------------------ | ------------------------------------------ | -------------------------------------------------- |
| `ref`      | `vault://` 참조    | 그 금고를 가진 사람(공유 금고 구성원 포함) | 기본값                                             |
| `sealed`   | age 암호문         | `[recipients]`에 공개키가 있는 사람        | Vault가 없는 팀원                                  |
| `value`    | 평문               | 누구나                                     | `NEXT_PUBLIC_*`, `LOG_LEVEL` 같은 비밀 아닌 값     |
| `provider` | provider 이름과 키 | 그 provider에 접근할 수 있는 사람          | Doppler, AWS Secrets Manager 같은 외부 저장소(6.2) |
| `lease`    | lease 이름         | 발급 권한(앱 키 등)을 가진 사람            | 실행마다 발급하고 회수하는 단기 토큰(6.2)          |

```toml
[project]
name = "folio"
vault = "dev" # 새 시크릿이 만들어질 금고(팀이면 공유 금고). 없으면 personal

[recipients] # sealed 값을 풀 수 있는 사람
rhseung = "age1..." # 내 age 개인키는 Vault 항목에 보관
teammate = "ssh-ed25519 AAAA..." # SSH 공개키도 받음

[env]
DATABASE_URL = { ref = "vault://dev/supabase/connection_string" }
STRIPE_SECRET_KEY = { ref = "vault://dev/stripe/secret_key", agent = "proxy" }
SENTRY_DSN = { sealed = "-----BEGIN AGE ENCRYPTED FILE-----..." }
NEXT_PUBLIC_SUPABASE_URL = { value = "https://xyz.supabase.co" }

[profiles.production.env]
DATABASE_URL = { ref = "vault://dev/supabase-prod/connection_string" }
```

- 프로필(dev, staging, prod)과 프로필별 값. 항목별 타입(텍스트, 시크릿, 숫자, 불리언, URL, JSON, 파일)과 설명. 필수 값이 비어 있으면 실행 전에 알려 준다.
- 시크릿마다 `agent` 정책을 붙인다: `exec`(기본), `proxy`, `read`, `deny`(5.1).
- `vault set NAME`은 `[project] vault` 금고에 API 토큰 항목(제목 NAME, 서비스 = 프로젝트 이름)을 만들고 `vault.toml`에는 항목 ID로 된 참조(`vault://<금고>/<항목 ID>/token`)만 추가한다. 제목이 같은 항목이 여러 프로젝트에 있어도 참조가 겹치지 않게 ID를 쓴다. 이미 참조가 있으면 그 항목의 값을 바꾼다(`ref.write`). 값은 맥 입력 창이나 숨김 프롬프트, stdin으로만 받는다(셸 기록에 안 남음). 앱과 폰에서도 같은 항목이 보인다.
- 항목은 `ref`, `sealed`, `value`, `provider`, `lease`(6.2) 중 하나만 쓴다. 모두 없으면 아직 값이 없는 키이고, `required = false`가 아니면 `vault run`이 실행 전에 빠진 키를 알려 준다. `type`(text, secret, number, boolean, url, json, file)은 `value`를 검사하고, 기본은 `value`면 text, 나머지는 secret이다.
- `vault.local.toml`은 커밋하지 않는 개인 덮어쓰기다. 같은 키는 항목째 바꾼다. 프로필은 `-p`나 `VAULT_PROFILE`로 고른다.
- `vault.toml`에는 "이 프로젝트가 원하는 grant" 제안만 적을 수 있다. 클론한 저장소가 스스로 권한을 가질 수는 없다.
- 앱 화면: 프로젝트 목록, 프로젝트별 키와 연결된 아이템, 프로필 비교, 만료된 토큰을 쓰는 프로젝트. 토큰 하나를 바꾸면 그 토큰을 참조하는 모든 프로젝트가 바뀐다.

**팀 공유**

- Vault를 쓰는 팀원: 공유 금고(CloudKit 공유, 금고 키를 팀원의 X25519 공개키로 봉인, [architecture.md 6.4](architecture.md#64-가족팀-공유))를 쓴다. 프로젝트마다 공유 금고를 만들고 초대하면 팀원의 `vault run`도 같은 `vault.toml`로 동작한다.
- Vault가 없는 팀원: `sealed` 값. age 형식(X25519)으로 암호화하고 SSH 공개키도 수신자로 받으므로 팀원은 `age`만으로 푼다. `vault env recipients add <GitHub 아이디>`는 그 사람의 GitHub SSH 공개키를 가져와 넣고 전부 다시 암호화한다. 팀원을 빼면 재암호화하고, 그 팀원이 본 값은 교체 대상으로 표시한다.
- `sealed` 값도 원본은 Vault 항목이다. `vault env seal`이 항목 값을 recipients에게 암호화해 파일에 쓰고, 항목이 바뀌면 `vault env reseal`이 다시 쓴다.
- 내 age 개인키는 `age identity`라는 API 토큰 항목에 두고 데몬이 메모리에서만 쓴다. 디스크 파일로 나오지 않고, 새 맥에서도 로그인만 하면 풀린다. `vault env recipients add me`가 없으면 만들고 공개키를 수신자로 넣는다.
- Linux, CI, Vault가 없는 팀원: 맥 데몬 없이 `vault` CLI만 쓴다. `VAULT_AGE_IDENTITY`(age 개인키 문자열, CI 시크릿)나 `VAULT_AGE_IDENTITY_FILE`(age 키 파일이나 암호 없는 SSH 개인키)을 주면 `vault run`이 `sealed`와 `value`만으로 실행한다. `ref` 항목이 있으면 봉인하라고 알리고 멈춘다(`required = false`면 건너뜀).

구현 메모:

- 암호화는 `age` 크레이트(X25519, SSH 수신자, ASCII armor)로 한다. 양자 내성 수신자(`age1pq1...`)도 받지만 age는 고전 수신자와 한 파일에 섞지 못하므로, 내 키는 SSH 키를 가진 팀원과 함께 쓸 수 있게 X25519로 만든다.
- `vault env seal NAME... | --all [-p]`는 `ref` 값을 데몬에서 받아 수신자 전원에게 암호화하고 `{ sealed = "...", from = "<원래 ref>" }`로 바꾼다. `from`은 `sealed`와만 같이 쓸 수 있다. `vault env reseal`은 모든 프로필의 sealed 항목을 `from`(없으면 지금 암호문을 데몬이 풀어서)에서 다시 암호화한다.
- `vault env recipients add <이름> [--github 아이디 | --key 공개키]`는 이름만 주면 GitHub 아이디로 보고 `https://github.com/<아이디>.keys`의 ssh-ed25519(없으면 ssh-rsa) 키를 넣은 뒤 다시 암호화한다. `rm`은 빼고 다시 암호화하며, 그 사람이 이미 본 값을 `rotate` 목록으로 돌려준다. `ls`는 목록.
- 데몬의 `daemon.use`는 항목마다 `ref` 또는 `sealed`를 받는다. 금고 안의 `AGE-SECRET-KEY-1`로 시작하는 값을 age 키로 써서 푼다. `daemon.age.identity`는 사람만 부른다.

## 4. CLI

`vault` CLI는 데몬에 붙는 얇은 클라이언트다. 1Password `op`와 fnox의 명령을 한 곳에 모은다.

| 명령                                                                      | 하는 일                                                                                     | 우선순위 |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------- |
| `vault unlock` / `lock` / `status`                                        | 데몬 잠금 해제(Touch ID), 상태 확인                                                         | 1        |
| `vault read <참조>`                                                       | 값 하나 읽기(`--json`). 에이전트가 부르면 `read` grant 없이는 거절(4.1)                     | 1        |
| `vault run [-p 프로필] -- <명령>`                                         | `vault.toml`이나 환경변수의 참조를 값으로 바꿔 실행, 출력의 값은 가림                       | 1        |
| `vault inject -i <템플릿> -o <파일>`                                      | 템플릿의 참조를 채워 파일 생성                                                              | 1        |
| `vault item list/get/create/edit`                                         | 아이템 관리, JSON 출력. 숨김 필드는 `--reveal` 없이 안 나옴                                 | 1        |
| `vault set NAME`                                                          | 프로젝트 폴더에 항목 생성, `vault.toml`에 참조 추가. `--if-absent`                          | 1        |
| `vault env init` / `import .env`                                          | `vault.toml` 생성, 기존 `.env`·`.envrc`를 흡수해 값은 Vault로, 원본 삭제, `.gitignore` 정리 | 1        |
| `vault env diff dev prod`                                                 | 프로필 간 빠진 키와 다른 값을 값은 가린 채 비교                                             | 1        |
| `vault env seal` / `reseal` / `recipients add·rm`                         | 팀 공유용 age 암호문 관리                                                                   | 1        |
| `vault env export --dotenv`                                               | 파일이 꼭 필요한 도구용, 디스크가 아닌 이름 있는 파이프로                                   | 2        |
| `vault env mount`                                                         | `.env` 자리에 FIFO를 두고 읽힐 때만 값을 내줌. 데몬이 잠겨 있으면 아무것도 안 줌            | 3        |
| `vault activate zsh` (fish) / `deactivate`                                | `cd`하면 그 폴더 프로필을 올리고 나가면 내림(4.4)                                           | 1        |
| `vault request NAME`                                                      | 없는 시크릿을 사람에게 요청(MCP `request_secret`과 같음)                                    | 1        |
| `vault mcp`                                                               | 에이전트용 MCP 서버(stdio)                                                                  | 1        |
| `vault grant add / ls / revoke`                                           | 에이전트 사전 권한                                                                          | 1        |
| `vault approval wait <id> --timeout N`                                    | 승인 대기                                                                                   | 1        |
| `vault agent setup <claude-code·codex·cursor>`                            | 에이전트 연결을 한 번에(4.3)                                                                | 1        |
| `vault proxy run [--sandbox] -- <명령>`                                   | 가짜 값 + 주입 프록시로 실행(5.7)                                                           | 2        |
| `vault lease ls` / `revoke`                                               | 단기 토큰 장부                                                                              | 3        |
| `vault audit`                                                             | 접근 기록(값은 기록 안 함)                                                                  | 1        |
| `vault generate --rules "..."`                                            | 비밀번호 생성(앱과 같은 생성기)                                                             | 1        |
| `vault ssh agent [--socket 경로]`                                         | SSH 키 아이템을 에이전트 소켓(`~/.vault/ssh-agent.sock`)으로. 서명마다 Vault 승인           | 2        |
| `vault ssh list`                                                          | SSH 키 아이템과 공개키                                                                      | 2        |
| `vault ssh git-setup <아이템> [--local]`                                  | Git이 이 키로 커밋·태그를 서명하게 설정(`key::` 공개키 + 에이전트)                          | 2        |
| `vault plugin add / ls / link`                                            | provider·lease·셸 플러그인 관리                                                             | 3        |
| `vault doctor`                                                            | 데몬, 앱 연결, 셸 훅, vault.toml, 남은 `.env`, 에이전트 MCP, 플러그인 점검. 값은 읽지 않음  | 1        |
| `vault cli search`, `vault schema`, `vault commands --json`, `vault docs` | 에이전트용 자기 설명(4.1)                                                                   | 1        |

세션: 맥에서는 데스크톱 앱과 연결해 Touch ID로 승인하고, 사람의 터미널 세션은 앱을 잠그거나 끌 때 끝난다. 앱이 갑자기 꺼져 알리지 못했으면 10분 무활동 때 끝난다. 에이전트는 세션 대신 grant로 동작한다.

잠금 해제 흐름: `vaultd`는 처음에 잠겨 있고 Touch ID를 직접 묻지 않는다. `vault unlock`은 데몬에 `daemon.unlock`을 빈 입력으로 보내고, 데몬은 `daemon.status`의 `unlock_requested`를 켠다. 앱이 이를 보고 Touch ID를 확인한 뒤 루트 키, 봉인된 키 묶음, 로컬 사본의 봉인된 레코드를 같은 소켓으로 넘긴다. CLI는 `--timeout`(기본 60초)까지 상태를 보며 기다린다. 데몬이 받은 값으로 바꾼 항목은 잠그기 전에 봉인해 두었다가 앱이 `daemon.changes`로 가져가 CloudKit에 올린다. 소켓은 0600이고, 연결한 프로세스의 uid가 데몬과 다르면 끊는다. 앱은 1초마다 상태를 보다가 요청이 켜져 있으면 Touch ID로 금고를 열고, Secure Enclave 사본으로 연 키 묶음(`device_copy`)과 로컬 사본 레코드를 넘긴다. Touch ID를 취소하면 앱이 `daemon.unlock-declined`를 보내고, 데몬은 요청을 끄고 `daemon.status`의 `unlock_declined`를 켠다. 입력 팔레트와 `vault unlock`은 이것을 보고 바로 멈춘다. 사람이 다시 부탁하면(`daemon.unlock`) 곧바로 묻고, SSH와 확장처럼 스스로 되풀이하는 요청은 취소하고 30초가 지나야 다시 묻는다. 앱이 이미 열려 있으면 요청이 없어도 데몬에 한 번 넘기고(데몬이 다시 뜨면 또 넘긴다), 앱의 로컬 사본이 바뀌면 `daemon.refresh`로 다시 넘긴다(잠긴 데몬을 열지는 않는다). 앱이 잠기거나 꺼지면, 또 앱이 잠긴 채 켜졌는데 데몬이 열려 있으면 `daemon.lock`으로 데몬도 잠근다. 앱이 열려 있는 동안에는 1분마다 `daemon.keep-open`을 보내 10분 무활동 잠금을 미룬다. 맥이 잠든 사이 무활동으로 잠겼으면(`daemon.status`의 `idle_locked`) 다시 넘긴다. 확장이나 `vault lock`으로 데몬만 잠갔을 때는 요청이 올 때 다시 넘기며, 앱이 열려 있으면 Touch ID를 묻지 않는다. 데몬의 `revision`이 바뀌면 앱이 열려 있을 때 `daemon.changes`를 가져와 코어와 로컬 사본에 넣고 CloudKit으로 올린다.

SDK: Swift, TypeScript, Python에 `resolve("vault://...")` 하나를 먼저 제공한다(2순위).

- 패키지: `sdk/swift`(SPM `VaultSDK`, `Vault.resolve`), `sdk/typescript`(`@vault/sdk`, `await resolve(...)`), `sdk/python`(`vault_sdk.resolve`). 셋 다 외부 의존성이 없다.
- 프로토콜은 CLI와 같다. `VAULT_SOCKET`, 없으면 `~/.vault/vaultd.sock`에 한 줄 JSON `{"op":"ref.read","input":{"ref":"vault://..."},"caller":{"caller":"human"}}`을 보내고 한 줄을 받는다. 답은 `{"ok":{"value":...}}`, `{"error":{"code","message"}}`, `{"needs-approval":{"op","message","id"}}` 중 하나다.
- 에이전트 셸에서 부르면 CLI처럼 `caller`를 에이전트로 알린다. 에이전트 목록은 `vault-core`의 `AGENT_VARS`와 같아야 하고 `cargo test`가 확인한다.
- 실패는 `VaultError`의 `code`로 가른다: `locked`, `not-found`, `denied`, `needs-approval`(승인 id 포함), `unavailable`(데몬 없음), `input`, `internal`.

`vault env mount`는 Next.js처럼 `.env` 파일을 직접 읽는 도구를 위한 것이다. 구현: 그 자리에 0600 FIFO를 만들고 누가 열 때마다 그 순간의 vault.toml과 데몬 값으로 dotenv 내용을 한 번 쓴다. 데몬이 잠겼거나 꺼져 있으면 빈 내용을 준다. 같은 자리에 진짜 파일이 있으면 `vault env import`를 먼저 하라고 거절하고, Ctrl-C·SIGTERM·SIGHUP에 FIFO를 지운다. FIFO는 누가 읽는지 구분하기 어려워서, 에이전트가 쓰는 프로젝트에서는 `vault run`이나 프록시를 쓴다.

### 4.1 에이전트 친화 CLI

사람에게는 리치 출력을, 에이전트에게는 스스로 찾아 쓰고 절대 멈추지 않는 인터페이스를 준다. Cloudflare `cf`처럼 핵심은 JSON 출력보다 찾기, 스키마, 멈추지 않기, 읽을 수 있는 오류다.

| 원칙           | 구현                                                                                                                                                                | 참고              |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------- |
| 출력 분리      | 터미널이면 리치 출력, 아니면 stdout에 결과 JSON만. 진행 표시·경고·오류는 항상 stderr. `--json`, `--fields`, 목록은 NDJSON                                           | `cf`, `gh --json` |
| 명령 찾기      | `vault cli search "<하려는 일>"`이 로컬 색인에서 맞는 명령 5개를 JSON으로. 첫 `--help`에서 이 명령을 알려줌                                                         | `cf cli search`   |
| 스키마 조회    | `vault schema <명령>`이 입력·출력 JSON Schema를, `vault commands --json`은 전체 명령 트리를                                                                         | `cf schema`       |
| 내장 문서      | `vault docs <주제>`가 오프라인 문서(grant, 정책, vault.toml 형식)                                                                                                   | `cf docs search`  |
| 멈추지 않기    | TTY가 없으면 프롬프트를 띄우지 않음. 승인이 필요하면 기다리지 않고 `approval_required`와 `approval_id`를 돌려주고, 에이전트가 `vault approval wait`로 기다릴지 정함 |                   |
| 구조화된 오류  | stderr에 `{code, message, hint, retryable, docs}`. 없는 명령은 가장 가까운 명령 제안                                                                                | `cf`              |
| 고정 종료 코드 | 0 성공, 1 기타, 2 사용법, 3 잠김, 4 승인 필요, 5 grant 범위 밖, 6 없음                                                                                              |                   |
| 안전한 쓰기    | 쓰는 명령은 모두 `--dry-run`. 삭제·덮어쓰기는 `--force` 없으면 변경 없이 종료. 다시 실행해도 같은 결과                                                              | `cf`              |
| 값 보호        | 에이전트가 부른 `vault read`는 `read` grant가 없으면 `use_run_instead` 오류와 대신 쓸 명령을 알려줌. 값은 인자가 아니라 stdin으로만 받음                            |                   |

### 4.2 하나의 명령 정의에서 CLI·MCP·문서를 만든다

명령마다 Rust에서 입력·출력 타입을 한 번 정의하고(`schemars`), 거기서 CLI 플래그, `vault schema` 출력, MCP 도구 정의, 검색 색인, 내장 문서를 생성한다. CLI와 MCP 동작이 어긋나지 않는다. MCP 도구에는 `readOnlyHint`, `destructiveHint` 주석도 붙인다.

#### 구현 메모

- op의 `access`는 `read`, `write`, `destroy`, `reveal` 넷이다. `destroy`(필드·섹션 삭제, 참조 덮어쓰기)는 CLI에서 `--force` 없이는 `force_required`(종료 코드 2)로 끝나고, MCP 도구에는 `destructiveHint`가 붙는다. `write`와 `destroy` 명령에는 `--dry-run`이 있고, 데몬의 `daemon.dry-run`이 op를 실행만 해 보고 바뀔 항목의 id와 제목을 돌려준다.
- 에이전트가 승인이 필요한 일을 하면 데몬이 요청을 남기고 `approval_id`를 돌려준다. `vault approval wait <id> --timeout N`(MCP `wait_for_approval`)은 승인 0, 거절 5, 만료 6, 시간 초과 4로 끝난다. 승인된 op는 데몬이 그때 실행하고 결과를 요청에 붙인다.
- 앱은 `daemon.requests`로 대기 중인 요청(값 없이 이름만)을 보고 `daemon.decide {id, approve, scope: once|grant, for}`로 답한다. `once`는 10분짜리 한 번 쓰는 grant이고 디스크에 남기지 않는다. 요청은 1시간이 지나면 만료된다.
- `vault cli search`는 명령 트리와 설명, 짧은 동의어 표로 점수를 매긴다. `vault commands --json`은 명령 트리, `vault docs <주제>`는 agent, grant, policy, vault-toml, exit-codes를 찍는다.
- 아이템 명령은 레지스트리 op에서 나온다: `vault item list [--type] [--query]`(값 없이, 검색은 제목과 숨기지 않은 값), `get`(숨김 값은 빼고), `get --reveal`·`reveal`(사람만, 에이전트는 종료 코드 5), `create`, `edit`(제목과 값 여러 개), 필드·섹션 단위 op. 값은 플래그가 아니라 stdin JSON으로 받는다.
- `vault generate`는 앱·확장과 같은 `vault-autofill`의 `password` 생성기를 쓴다. `--rules`는 Apple passwordrules 문법, `--site <호스트>`는 번들한 Apple password-manager-resources 사이트 규칙, `--length`, `--words N`(발음할 수 있는 여섯 글자 묶음), `--pin N`, `--no-ambiguous`. 기본은 20자, 대·소문자·숫자·안전한 특수문자 각 하나 이상. 범위 밖 값은 버리고 다시 뽑아 편향을 없앤다.
- stderr가 터미널이 아니면 오류는 `{code, message, hint, retryable, docs}` 한 줄이고, clap 사용법 오류에는 `suggestion`이 붙는다.

### 4.3 에이전트 연결은 명령 하나로

`vault agent setup claude-code`(또는 `codex`, `cursor`):

- **MCP**: 프로젝트 `.mcp.json`에 `vault mcp` 등록.
- **스킬**: `.claude/skills/vault/SKILL.md` 설치. ".env를 읽지 말고 `vault run`", "`approval_required`가 오면 사용자에게 알리고 `vault approval wait`", "없는 시크릿은 `request_secret`" 같은 절차. 본문은 `vault docs`에서 생성해 버전이 어긋나지 않게 한다.
- **훅**: Claude Code `PreToolUse` 훅으로 `cat .env`, `printenv`, 키 파일 읽기와 값 출력을 막고 대신 쓸 `vault` 명령을 알려준다. 커밋 전 평문 시크릿 검사.
- **문맥 파일**: `CLAUDE.md`나 `AGENTS.md`에 이 프로젝트의 시크릿 이름과 쓰는 법을 짧게 추가.
- **grant 제안**: 마지막에 이 에이전트용 grant를 만들지 묻고, 여기서만 Touch ID를 쓴다.

#### 구현 메모

- 에이전트별 위치: Claude Code는 `.mcp.json`, `.claude/skills/vault/SKILL.md`, `.claude/settings.json` 훅, `CLAUDE.md`. Codex는 `.codex/config.toml`의 `[mcp_servers.vault]`, `.agents/skills/vault/SKILL.md`, `AGENTS.md`. Cursor는 `.cursor/mcp.json`, `.cursor/rules/vault.mdc`, `AGENTS.md`.
- 문맥 파일에는 `<!-- vault:begin -->`와 `<!-- vault:end -->` 사이만 쓰고 다시 실행하면 그 사이만 바꾼다.
- 훅은 `vault agent hook`이 `PreToolUse` 입력을 읽어 판단하고, 막을 때는 종료 코드 2와 이유를 stderr로 돌려준다. 막는 것: `.env*`(`.example`, `.sample` 제외)·키 파일·`~/.ssh`·`vault.local.toml` 읽기, `printenv`와 인자 없는 `env`·`export`·`set`, 명령줄에서 시크릿 변수 펼치기(`$NAME`), 시크릿 파일이 스테이징된 `git commit`.
- `vault agent setup`은 에이전트 셸에서 부르면 거절한다. grant 제안은 터미널에서만 묻고, 아니면 만들 명령만 알려준다.
- 셸 래퍼: `~/.config/vault/config.toml`의 `[shell] agents`에 에이전트 명령을 넣으면 `vault activate`가 그 명령을 감싸, 셸 훅이 올린 참조 시크릿(`__VAULT_SECRET_KEYS`)을 빼고 실행한다. setup이 이 목록에 에이전트를 더한다.

출처: [cf 출시 글](https://blog.cloudflare.com/cloudflare-cf-cli-launch/), [cf 에이전트 문서](https://developers.cloudflare.com/cf/agents/)

### 4.4 셸 훅: `vault activate`

`vault.toml`이 있는 폴더에 들어가면 그 프로필의 시크릿을 셸 환경에 올리고, 나가면 내린다. fnox의 셸 통합(`src/commands/hook_env.rs`, `src/shell/zsh.rs`)과 같은 구조다.

```sh
# ~/.zshrc
eval "$(vault activate zsh)"
```

```sh
# ~/.config/fish/config.fish
vault activate fish | source
```

`vault activate`는 `precmd`와 `chpwd` 훅에 `vault hook-env`를 걸고, `vault`를 셸 함수로 감싼다. `vault hook-env`는 프롬프트마다 돌지만 아래 중 하나가 바뀌었을 때만 데몬에 묻는다. 바뀐 게 없으면 아무것도 하지 않고 바로 끝난다.

- 현재 폴더부터 위로 찾은 `vault.toml`, `vault.local.toml`의 경로와 수정 시각
- `VAULT_PROFILE` 같은 `VAULT_*` 환경 변수
- 데몬의 항목 리비전(앱이나 다른 기기에서 값이 바뀐 경우)
- 잠금 상태

훅은 절대 프롬프트를 띄우지 않는다. Touch ID도 요청하지 않는다.

#### 터미널에 찍히는 것

출력은 stderr로 한 줄이다. 키 이름만 보여주고 값은 보여주지 않는다. 새로 올라간 것과 값이 바뀐 것은 `+`, 내려간 것은 `-`다.

```text
~/Developer $ cd folio
vault: +3 DATABASE_URL, SENTRY_DSN, NEXT_PUBLIC_SUPABASE_URL
~/Developer/folio $ cd ../vault
vault: +1 -3 APPLE_TEAM_ID, DATABASE_URL, SENTRY_DSN, NEXT_PUBLIC_SUPABASE_URL
~/Developer/vault $ cd ..
vault: -1 APPLE_TEAM_ID
```

터미널 폭을 넘으면 들어가는 데까지 키를 쓰고 `...`로 줄인다. 아무것도 바뀌지 않은 프롬프트에서는 아무것도 찍지 않는다.

잠겨 있어서 올리지 못하면 그 폴더에 들어갈 때 한 번만 찍는다. 같은 폴더에서 프롬프트가 다시 떠도 반복하지 않는다.

```text
~/Developer $ cd folio
vault: locked, run vault unlock
~/Developer/folio $ vault unlock
vault: +3 DATABASE_URL, SENTRY_DSN, NEXT_PUBLIC_SUPABASE_URL
```

`vault unlock`은 셸 함수라서 잠금을 풀자마자 훅을 한 번 더 돌린다. 다음 프롬프트까지 기다리지 않는다.

시크릿 하나를 못 가져오면(항목이 지워졌거나 참조가 틀림) 나머지는 올리고 그 키만 알린다. 다음 프롬프트에서 다시 시도한다.

```text
vault: +2 DATABASE_URL, SENTRY_DSN
vault: STRIPE_SECRET_KEY not found (vault://dev/stripe/secret_key)
```

#### 출력 조절

```sh
export VAULT_SHELL_OUTPUT=none    # 아무것도 안 찍음
export VAULT_SHELL_OUTPUT=normal  # 위의 한 줄 요약(기본)
export VAULT_SHELL_OUTPUT=debug   # 키마다 한 줄, 건너뛴 키와 이유까지
```

`~/.config/vault/config.toml`의 `[shell] output`으로도 정한다. 환경 변수가 이긴다.

`debug`에서는 이렇게 찍는다.

```text
vault: hook-env in ~/Developer/folio (profile default)
vault: loaded 3 secret(s):
  + DATABASE_URL
  + SENTRY_DSN
  + NEXT_PUBLIC_SUPABASE_URL
vault: skipped 1 secret(s):
  ~ STRIPE_SECRET_KEY (agent = proxy)
```

#### 무엇이 셸에 올라가나

셸 환경에 있는 값은 그 셸에서 띄운 모든 프로그램이 본다. 에이전트도 마찬가지다. 그래서 `agent` 정책(5.1)에 따라 올리는 범위를 나눈다.

| 정책    | 사람의 셸 | 에이전트 셸                          |
| ------- | --------- | ------------------------------------ |
| `value` | 올림      | 올림                                 |
| `read`  | 올림      | grant가 있을 때만 올림               |
| `exec`  | 올림      | 안 올림. `vault run`으로만           |
| `proxy` | 안 올림   | `vault proxy run` 아래에서만 가짜 값 |
| `deny`  | 안 올림   | 안 올림                              |

- `proxy`와 `deny`는 에이전트에게 값이 새면 안 된다고 표시한 것이라, 사람의 셸에도 올리지 않는다. 사람은 `vault run -- pnpm dev`로 쓴다. 터미널 세션이 살아 있는 동안은 Touch ID를 다시 묻지 않는다.
- 항목마다 `shell = false`로 셸에서 뺄 수 있다. 프로젝트 전체는 `[shell] load = "plain"`으로 `value`만 올리게 한다.
- 에이전트 셸은 `CLAUDECODE`처럼 에이전트가 설정하는 환경 변수와 데몬의 호출자 확인(5.5)으로 판단한다.
- 사람의 셸에서 에이전트를 띄울 때도 막는다. `vault agent setup`으로 등록한 명령(`claude`, `codex`)은 `vault activate`가 셸 함수로 감싸서, 실행 직전에 셸에 올린 `exec`·`read` 키를 환경에서 뺀다.

#### 끄기

`vault deactivate`는 훅을 떼고 올렸던 키를 현재 셸에서 내린다. 셸을 닫으면 환경도 같이 사라지므로 따로 할 일은 없다.

#### 구현 메모

- 셸에 남기는 상태는 `__VAULT_LOADED`(올린 키 이름), `__VAULT_STATE`(위 네 가지를 이은 지문), `__VAULT_LOCKED_DIR`(잠김을 알린 폴더)뿐이다. 값의 해시는 남기지 않고, 바뀐 값은 현재 환경의 값과 비교해 찾는다.
- 데몬의 항목 리비전은 `daemon.status`의 `revision`이다. 값이 하나라도 있는 `vault.toml` 아래에서만 데몬에 묻는다.
- 잠겨 있는 동안 이미 올린 값은 내리지 않는다. 새 키만 못 올리고 잠김을 알린다.
- 에이전트 셸은 `CLAUDECODE`, `CODEX_SANDBOX`, `CURSOR_AGENT`, `GEMINI_CLI` 중 하나가 있으면으로 본다.
- `vault env import`는 `NEXT_PUBLIC_`, `VITE_`, `PUBLIC_`, `EXPO_PUBLIC_`, `REACT_APP_`, `NUXT_PUBLIC_`, `GATSBY_`로 시작하는 키와 `NODE_ENV`, `LOG_LEVEL`, `PORT`, `HOST`, `TZ`, `DEBUG`, `RUST_LOG`는 `value`로, 나머지는 Vault 항목과 `ref`로 옮긴다. 다 옮긴 뒤 원본을 지우고 `.gitignore`에 `.env`, `.env.*`, `!.env.example`을 더한다(`--keep`이면 지우지 않음).
- `vault env import`는 주석, 빈 줄, 순서를 그대로 옮긴다. 줄 주석은 다음 키 앞에, 값 뒤 `# ...`는 그 키 뒤에 붙는다. `# KEY=값`처럼 주석으로 막아 둔 줄은 vault.toml이 커밋되는 파일이라 `# KEY=`로 이름만 남기고 값은 버리며, 결과의 `skipped`에 알린다. 이미 있거나 빈 키를 건너뛰면 그 앞 주석은 다음 키로 넘어간다.
- `vault env export`(`mount`도 같음)는 vault.toml `[env]`(프로필이면 그 뒤 `profiles.<p>.env`)의 키 순서와 주석을 따라 쓰고, vault.local.toml에만 있는 키는 뒤에 이름순으로 붙인다.
- `vault env diff`는 값을 찍지 않는다. 참조가 달라도 데몬이 열려 있으면 값끼리 비교해 `same value`로 알려 준다. 기본 프로필 이름은 `default`다.

## 5. 에이전트 계층

에이전트가 겪는 병목과 해법:

| 병목                                | 지금                                            | Vault                                                                                |
| ----------------------------------- | ----------------------------------------------- | ------------------------------------------------------------------------------------ |
| 시크릿마다 생체 인증 요구           | `op`가 터미널 세션마다 다시 물어 사람이 불려 옴 | grant로 미리 판단, 범위 안은 승인 없이                                               |
| 테스트·개발 서버 실행               | `.env`를 읽게 두거나 값을 채팅에 붙여넣음       | `vault run`·`run` 도구로 실행만 대신, 출력의 값은 가림                               |
| 새 API 키 필요                      | 사람이 키를 채팅에 붙여넣어 로그와 문맥에 남음  | `request_secret`으로 사람 기기에 입력 창, 값은 바로 Vault로, `vault.toml`에는 참조만 |
| `.env`·키 파일을 실수로 읽거나 커밋 | 막을 장치 없음                                  | 훅으로 차단, 커밋 전 평문 검사                                                       |
| 대시보드 로그인                     | 사람이 대신                                     | 웹 로그인 대행(3순위): Vault가 채우고 에이전트는 값을 받지 않음                      |
| 무엇을 썼는지 모름                  | 기록 없음                                       | 에이전트·시크릿·명령 단위 감사 기록                                                  |

### 5.1 정책

| 정책          | 에이전트가 보는 것     | 동작                                           | 맞는 곳                                 |
| ------------- | ---------------------- | ---------------------------------------------- | --------------------------------------- |
| `deny`        | 이름도 안 보임         | 목록에서 빠짐                                  | 결제 실키, 프로덕션 DB                  |
| `proxy`       | 가짜 값                | 프록시가 허용된 호스트·헤더에만 진짜 값을 끼움 | OpenAI, Stripe, GitHub 같은 HTTP API 키 |
| `exec` (기본) | 명령 출력, 값은 가려짐 | 값을 주입해 실행하고 출력에서 지움             | 마이그레이션, 테스트, 시드 스크립트     |
| `read`        | 실제 값                | `get_secret`이 값을 돌려줌                     | 값 자체가 필요한 드문 경우              |

### 5.2 vault mcp 도구

- `list_secrets`: 이름, 설명, 정책만. 값은 없다.
- `run`: 시크릿을 주입해 실행한다. 출력에서 원래 값뿐 아니라 base64, URL 인코딩, hex로 바뀐 값도 지운다(fnox는 원래 값만).
- `request_secret`: 없는 시크릿을 요청한다. 입력 창은 브라우저 페이지가 아니라 Vault(맥 떠 있는 패널 또는 아이폰 알림)에 뜨고, 값은 바로 Vault 항목이 된다. 에이전트는 저장됐다는 사실만 받는다. 1Password에 없는 차별점이다.
- `request_access`: `deny`가 아닌 시크릿 중 아직 허락되지 않은 것을 요청한다.
- `get_secret`: `read` 정책 시크릿에만 있고 기본으로 꺼져 있다.

대부분의 코딩 에이전트는 셸 명령을 잘 쓰므로 CLI가 기본이고, MCP는 같은 정의에서 생성한 얇은 층이다(4.2).

### 5.3 사전 권한 부여 (grant)

| 항목       | 예시                                       | 뜻                                 |
| ---------- | ------------------------------------------ | ---------------------------------- |
| 프로젝트   | `~/dev/folio` + git remote `rhseung/folio` | 이 폴더에서 실행될 때만 유효       |
| 에이전트   | `claude-code`                              | 호출자 확인을 통과한 그 에이전트만 |
| 시크릿     | `STRIPE_*`, `DATABASE_URL`                 | 나머지는 목록에도 안 보임          |
| 방식       | `proxy`, `exec`                            | `read`는 따로 넣어야만 허용        |
| 명령(선택) | `pnpm *`, `prisma migrate *`               | `exec`를 이 패턴으로 제한          |
| 기간       | `30d`(기본 제안), `until-revoked`          | 끝나면 자동 만료                   |

```sh
vault grant add --project . --agent claude-code \
  --secrets 'STRIPE_*,DATABASE_URL' --mode proxy,exec --for 30d   # 여기서만 Touch ID
vault grant ls
vault grant revoke <id>        # 즉시 효력, 진행 중인 프록시 세션도 끊김
```

- grant는 이 맥에만 저장한다.
- 범위 안의 사용은 승인 없이 통과하고 감사 로그에만 남는다. 범위 밖 요청(다른 시크릿, `read`, 다른 폴더)만 맥이나 아이폰·워치로 승인을 묻는다. "이번만"과 "grant에 추가"를 고를 수 있다.
- 맥 앱(개발자 탭, 메뉴 막대)에 활성 grant와 최근 사용이 보이고 바로 철회한다.

구현 메모:

- grant 규칙은 `vault-core`의 `grants::grant`에 있다. 시크릿과 명령 패턴은 `*`만 쓰는 glob이다. 요청 방식은 vault.toml 정책보다 넓을 수 없다(read ⊃ exec ⊃ proxy, deny는 없음). `--command`를 주면 `exec`는 그 패턴에 맞는 명령에서만 통한다.
- grant는 데몬 소켓 폴더의 `grants.json`(0600)에 둔다. 값은 들어 있지 않다. `vault grant add`의 기본 기간은 30일이다.
- 값이 나가는 길은 데몬의 `daemon.use` 하나다. `vault run`과 MCP `run`(exec), `get_secret`(read)이 이걸 쓴다. 사람은 그대로 통과하고, 에이전트는 grant 밖의 키가 하나라도 있으면 승인 요청이 남고 `approval_required`(종료 코드 4)를 받는다. 에이전트가 부른 `vault run`은 `--no-masking`이 무시된다.
- 에이전트는 grant를 만들 수 없다(`daemon.grant.add`는 승인으로 돌린다). 잠금, 잠금 해제, 변경 가져가기, 요청 목록도 사람과 앱만 한다.
- CLI는 `CLAUDECODE`, `CODEX_SANDBOX`, `CURSOR_AGENT`, `GEMINI_CLI`가 있으면 에이전트로 알린다. MCP는 `initialize`의 `clientInfo.name`을 에이전트 이름으로 쓴다. 5.5절의 코드 서명·부모 프로세스 확인이 붙으면 이 신고를 검증한다.
- `get_secret`은 `vault mcp --allow-get-secret`으로 켤 때만 도구 목록에 나온다.
- 감사 기록: 데몬이 요청마다 `{at_ms, agent, op, outcome, detail}`를 소켓 폴더의 `audit.jsonl`(0600)에 한 줄씩 남긴다. detail에는 시크릿 이름, 항목 id, 명령, 프로젝트만 넣고 값과 참조 주소, 잠금 해제 키는 넣지 않는다. 상태 조회 같은 읽기 전용 제어 요청은 남기지 않는다. 5MB를 넘으면 `audit.jsonl.1`로 돌리고, 최근 5000줄은 메모리에서 `daemon.audit {since_ms, agent, op, limit}`로 읽는다. 에이전트는 읽을 수 없다. `vault audit [--since 1d] [--agent] [--op] [--limit]`은 터미널이면 한 줄씩, 아니면 NDJSON으로 찍는다.

### 5.4 잠금 상태에서도 쓰는 방법

Vault 전체를 풀려면 Touch ID가 필요하다. 그래서 grant마다 별도 키를 두고, grant에 든 시크릿만 그 키로 다시 암호화해 로컬에 캐시한다.

- grant 키는 Secure Enclave 키로 감싸 Keychain에 두고, 접근 조건은 "맥이 로그인·잠금 해제 상태"만 건다. 생체 조건은 걸지 않는다.
- 맥을 재부팅하거나 Vault가 잠겨도 grant된 시크릿은 계속 쓸 수 있고, 나머지는 잠긴 채로 남는다.
- 항목 값이 바뀌면 데몬이 다음 잠금 해제 때 캐시를 갱신한다. 철회하면 키와 캐시를 함께 지운다.
- 구현: grant 키(32바이트)는 앱이 만들어 Secure Enclave P-256 키(`.privateKeyUsage`만, `WhenUnlockedThisDeviceOnly`)로 감싸 키체인에 둔다. 데몬 상태의 `grant_key`가 꺼져 있으면(데몬이 막 떴으면) 앱이 `daemon.grant-key`로 넘긴다. 에이전트는 이 op를 부를 수 없다.
- 캐시는 소켓 폴더의 `grant-cache.bin`(0600) 하나이고 XChaCha20-Poly1305로 봉인한다. 칸은 (프로젝트, 이름, 참조나 봉인 값)이라 vault.toml의 참조가 바뀌면 옛 값을 내주지 않는다. 에이전트가 풀린 데몬에서 grant 안의 값을 한 번 받아 가면 그 값이 캐시에 들어간다.
- 잠긴 데몬은 에이전트 요청의 칸이 전부 캐시에 있을 때만 캐시에서 답한다. 하나라도 없으면 `locked`다. 사람의 요청은 캐시를 쓰지 않는다.
- grant를 철회하거나 기간이 끝나면 그 grant만 덮던 칸을 바로 지운다.

### 5.5 호출자 확인

생체 인증을 빼는 대신, 데몬이 "지금 부르는 게 grant를 받은 그 에이전트인가"를 기계적으로 확인한다.

1. **소켓 상대**: Unix 소켓 peer 정보(macOS audit token)로 호출 프로세스를 얻는다. PID는 재사용될 수 있어 audit token을 쓴다.
2. **CLI 서명**: 호출자가 내 인증서로 서명된 진짜 `vault` 바이너리인지 코드 서명(Team ID)으로 확인한다. 임의 스크립트가 소켓에 붙어도 거절된다.
3. **에이전트**: 부모 프로세스 체인을 거슬러 에이전트를 찾는다. 서명된 앱이면 서명자로, 아니면 실행 파일 경로와 해시로 식별한다. 업데이트로 해시가 바뀌면 한 번만 다시 묻는다.
4. **프로젝트**: 작업 폴더와 git remote가 grant와 맞는지 본다.
5. **MCP 연결**: 기본은 stdio라 위 1~4가 인증 역할을 한다. 원격 에이전트용 HTTP 모드는 MCP 명세의 OAuth로 grant마다 토큰을 발급한다.

### 5.6 grant로도 막지 못하는 것

에이전트는 내 사용자 권한으로 돈다. `exec` 권한이 있으면 `sh -c 'echo $KEY | base64'`처럼 값을 빼낼 방법이 남는다. 그래서 HTTP API 키는 `proxy`로만 grant하고, `exec`는 명령 패턴을 묶고, 중요한 것은 `--sandbox`와 함께 쓴다. 마스킹은 실수를 막는 장치이지 악의적인 에이전트를 막는 장치가 아니다. 진짜 방어선은 좁은 grant다.

### 5.7 프록시와 샌드박스

`vault proxy run -- claude`는 에이전트 환경에 가짜 값과 `HTTPS_PROXY`, 임시 CA만 넣는다. 데몬 안의 프록시가 규칙에 맞는 요청에서만 헤더의 가짜 값을 진짜로 바꾸고, 응답에 진짜 값이 섞여 오면 다시 가짜로 바꾼다. 규칙이 없는 호스트는 기본으로 막고, `pass`에 적은 호스트만 풀지 않고 그대로 잇는다. 에이전트가 자기 API(예: `api.anthropic.com`)와 패키지 저장소에 닿으려면 `pass`에 적는다.

```toml
[proxy]
pass = ["api.anthropic.com", "registry.npmjs.org"]

[proxy.rules.stripe]
secret = "STRIPE_SECRET_KEY" # [env]에 있는 이름
host = "api.stripe.com" # *만 쓰는 glob
header = "Authorization" # 기본값
format = "Bearer {}" # 기본값. 헤더가 없을 때 이 모양으로 만든다
methods = ["GET", "POST"] # 비우면 전부
paths = ["/v1/*"] # 비우면 전부
```

- 진짜 값은 vaultd 밖으로 나가지 않는다. `daemon.proxy.start`가 grant(`proxy` 방식)를 확인하고 값을 데몬 프록시 세션에만 넣은 뒤, 부른 쪽에는 포트, 세션 토큰, CA, 가짜 값만 돌려준다. `daemon.use`는 `proxy` 방식을 거절한다.
- 가짜 값은 진짜와 길이, 글자 종류, 접두사(`sk_live_`, `ghp_`)가 같다. 응답을 같은 길이로 바꿔야 `Content-Length`와 청크 크기가 그대로 맞고, SDK의 형식 검사도 통과한다.
- 요청 헤더에 가짜 값이 있으면 그 자리만 바꾸고, 헤더가 없으면 `format`으로 만든다. 다른 값이 이미 있으면 건드리지 않는다. 응답을 바꾸려고 `Accept-Encoding: identity`, `Connection: close`로 보낸다.
- 평문 HTTP에는 진짜 값을 싣지 않는다. 평문은 `pass` 호스트만 통과한다.
- CA는 데몬이 뜰 때 메모리에서 만들고 디스크에 쓰지 않는다. 호스트 인증서는 30일짜리를 그때그때 만든다. CLI는 CA(공개 인증서)만 임시 폴더에 써서 `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`, `REQUESTS_CA_BUNDLE`, `CURL_CA_BUNDLE`, `GIT_SSL_CAINFO`, `DENO_CERT`로 알리고 끝나면 지운다. Node는 `NODE_USE_ENV_PROXY=1`로 프록시 변수를 읽는다.
- 세션은 명령이 끝나거나, grant를 거두거나, 금고가 잠기면 닫힌다.
- 구현은 rustls + rcgen으로 데몬 안에 직접 했다(hudsucker는 tokio·hyper 전체를 끌고 와서 쓰지 않음).

`--sandbox`는 맥에서 `sandbox-exec` 프로필로 이 기기 밖으로 나가는 연결(프록시와 localhost 개발 서버, 유닉스 소켓만 허용)과 `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`, `~/.docker`, `~/.config/gh`, `~/.config/vault`, `~/.netrc`를 막는다.

### 5.8 에이전트 셸 감지

에이전트 셸은 `CLAUDECODE`처럼 에이전트가 설정하는 환경 변수와 호출자 확인(5.5)으로 판단한다. 셸 훅은 에이전트 셸에 `value`와 grant 받은 `read`만 올리고, `proxy`는 `vault proxy run` 아래에서만 가짜 값으로 넣는다(4.4).

### 5.9 그 밖의 에이전트 기능

- 웹 로그인 대행(3순위): 브라우저 에이전트가 로그인 화면에 오면 Vault가 직접 채우고 에이전트는 값을 받지 않는다([1Password for Agents](https://1password.com/press/2026/october/1password-for-agents-trust-layer-personal-ai-agents)).
  - 입구는 `vault login [SITE] [--cdp http://127.0.0.1:9222] [--item 항목]`과 MCP 도구 `login`. 에이전트가 모는 Chromium 계열 브라우저의 Chrome DevTools 주소에 붙는다. 주소는 이 기기(`127.0.0.1`, `localhost`, `[::1]`)만 받는다.
  - 사이트는 에이전트가 말한 값이 아니라 브라우저 탭의 실제 주소로 정한다. 그 주소에 저장된 로그인만 후보이고, 여러 개면 `--item`으로 고른다.
  - 입력란은 자동완성과 같은 분류기(`vault-autofill`)로 사용자 이름, 비밀번호, 일회용 코드를 찾는다. 채우고 제출한 뒤 페이지가 바뀌면 남은 칸(예: 2단계 코드)을 최대 3번까지 이어서 채운다.
  - 데몬 `daemon.login`은 매번 승인을 받는다(grant로 건너뛰지 않음). 승인 패널에는 사이트와 항목이 보인다. 승인 결과의 값은 `vault login`이 만들어 출력하지 않는 claim을 댄 요청에 한 번만 돌려준다. 요청 id만 아는 에이전트는 `daemon.approval`로 값을 받지 못한다.
  - 돌려주는 것은 채운 칸 이름, 못 채운 칸, 지금 호스트뿐이다. 값은 `Zeroizing`에 두고 브라우저에 넣은 뒤 지운다. 다만 같은 브라우저를 모는 에이전트는 DevTools로 입력란을 읽을 수 있으므로, 이 기능은 값을 대화와 로그에 남기지 않는 것이지 브라우저 안의 값을 숨기는 것은 아니다.
- 평문 시크릿 탐지(3순위): 홈 폴더의 `.env`, `~/.ssh`의 암호 없는 키를 찾아 Vault로 옮기라고 안내한다.
- 평문 시크릿 탐지(3순위): `vault scan`. 값은 어디에도 찍지 않고 파일, 줄, 칸, 길이, 규칙만 알린다.
  - `vault scan [경로...]`: Git 저장소면 추적 파일과 무시되지 않은 새 파일, 아니면 폴더 전체를 읽는다. 잠금 파일, 1MB 넘는 파일, 바이너리는 건너뛴다. `.env`, 키 파일 같은 시크릿 파일은 내용과 상관없이 알린다.
  - `vault scan --staged`: 다음 커밋에 들어갈 인덱스 내용을 본다. `--install-hook`이 `.git/hooks/pre-commit`에 이 검사를 한 줄 더한다(있던 훅은 그대로). Claude Code 훅도 `git commit` 전에 같은 검사를 하고, 걸리면 위치만 알려 주며 막는다.
  - `vault scan --home`: 홈 폴더(6단계, `Library`, 캐시, 도구 폴더 제외)에서 값이 든 `.env`와 `~/.ssh`의 암호 없는 개인키를 찾고, 옮길 명령(`vault env import`, `vault ssh import`)을 함께 준다. `vault ssh import <파일>`은 키를 SSH 키 항목(`item.ssh-import`, 같은 지문이면 새로 만들지 않음)으로 옮기고 파일을 지운다(`--keep`으로 남김).
  - 탐지 규칙은 `catalog/secret-rules/<규칙>.toml` 하나에 하나다. `pattern`(첫 묶음이 값), `keywords`(줄에 하나라도 있어야 정규식을 돈다), `entropy`(최소 섀넌 엔트로피), `mixed`(글자와 숫자가 섞여야 함), `generic`(모양이 정해진 규칙 뒤에 돈다). `vault://` 참조, `${...}` 같은 자리표시, `example`·`changeme` 같은 낱말은 넘어간다. 줄 끝에 `# vault-scan: allow`를 달면 그 줄은 보지 않는다.
  - 찾은 것이 있으면 종료 코드 1과 `secrets_found` 오류를 낸다.

## 6. 플러그인

세 종류이고 각각 Rust trait 하나다. 내장 구현과 Lua 플러그인이 같은 trait를 따른다. 처음에는 실제로 쓰는 것(`gh`, `vercel`, `supabase`)만 만들고 필요해질 때 하나씩 추가한다.

| 종류                            | trait 메서드                                 | 내장 구현                             | 예시 플러그인                               |
| ------------------------------- | -------------------------------------------- | ------------------------------------- | ------------------------------------------- |
| provider (값을 어디서 가져오나) | `get`, `get_batch`, `put`, `encrypt`, `test` | `vault`(항목), `age`(sealed), `plain` | AWS Secrets Manager, Doppler, 회사 내부 API |
| lease (단기 토큰 발급)          | `mint`, `renew`, `revoke`                    | `github-app`, `command`               | Cloudflare, Supabase, AWS STS               |
| shell (CLI 도구 인증)           | TOML 선언                                    | 6.1의 20개                            | 필요할 때 추가                              |

- Lua 런타임은 `mlua`. 헬퍼 모듈(`http`, `json`, `cmd`, `log`, `base64`)과 훅 구성은 fnox의 Lua provider를 참고한다.
- 플러그인은 git 저장소(`owner/repo#tag`)나 로컬 경로로 설치하고, `vault.toml`의 `[plugins]`에 고정 버전을 적는다.

### 6.1 shell 플러그인

"어떤 실행 파일에, 항목의 어떤 칸을, 어떤 환경 변수나 파일로 넘길지"를 적은 TOML 하나다. 내장 플러그인은 `catalog/plugins/<이름>.toml`에 있고(gh, glab, vercel, supabase, wrangler, aws, npm, cargo, stripe, flyctl, heroku, doctl, netlify, hcloud, sentry-cli, railway, pulumi, ngrok, terraform, twilio, infisical, cf), 같은 형식으로 `~/.config/vault/plugins/<이름>.toml`에 두면 내장보다 먼저 쓴다.

```toml
# catalog/plugins/aws.toml
id = "aws"
name = "AWS CLI"
executable = "aws"
type = "api-token"

[[env]]
name = "AWS_ACCESS_KEY_ID"
field = "access key id"
label = { ko = "액세스 키 ID", en = "Access key ID" } # 타입에 없는 칸은 이 이름의 사용자 정의 칸

[[env]]
name = "AWS_SECRET_ACCESS_KEY"
field = "token"
```

- `vault plugin add aws --item vault://개인/AWS`가 `~/.config/vault/config.toml`의 `[plugins.aws]`에 항목을 적는다. 칸 하나만 다른 데서 가져오려면 `--env NAME=vault://...`.
- `vault activate`가 설정된 도구를 셸 함수로 감싼다. `aws s3 ls`는 `vault plugin run aws -- s3 ls`가 되고, 값은 `vault run`과 같은 길(데몬의 `daemon.use`, grant, 출력 가리기)로 넘어간다.
- 환경 변수로 토큰을 받지 않는 도구는 `[[file]]`로 임시 파일을 만든다. npm은 사용자 `~/.npmrc` 내용 뒤에 `//registry.npmjs.org/:_authToken=<값>` 줄을 붙인 0600 임시 파일을 `NPM_CONFIG_USERCONFIG`로 주고, 실행이 끝나면 지운다.
- 플러그인은 칸 이름까지 미리 알 수 있어야 해서 `vault plugin list`가 타입과 필요한 사용자 정의 칸을 보여 준다.

### 6.2 provider·lease 플러그인

`vault.toml`에 이름 붙인 provider와 lease를 두고, 변수는 `provider` 또는 `lease`로 그것을 가리킨다. 한 변수의 출처는 `ref`, `sealed`, `value`, `provider`, `lease` 중 하나다.

```toml
[plugins]
doppler = "acme/vault-doppler#v1.2.0" # 고정 태그만
team = { path = "tools/vault-team.lua" }

[providers.doppler]
plugin = "doppler"
token = "vault://dev/Doppler/token" # 설정 값도 Vault 참조로

[providers.op]
kind = "command"
get = ["op", "read", "op://dev/{key}"]

[leases.gh]
kind = "github-app"
app_id = 123456
installation_id = 7890
private_key = "vault://dev/GitHub App/private key"
permissions = { contents = "read", pull_requests = "write" }

[leases.cf]
kind = "command"
mint = ["./scripts/cf-token", "mint"]
revoke = ["./scripts/cf-token", "revoke"] # 값은 stdin으로
ttl = 3600

[env]
DATABASE_URL = { provider = "doppler", key = "DB_URL" } # key가 없으면 변수 이름
GITHUB_TOKEN = { lease = "gh" }
```

- 내장 provider는 `ref`(vault), `sealed`(age), `value`(plain)와 `kind = "command"`, 내장 lease는 `github-app`과 `command`다.
- 설정 값 중 `vault://` 참조는 실행 전에 데몬이 채운다. 에이전트는 그 설정을 쓰는 변수의 grant로 받고(`daemon.use`의 `for`), provider·lease 변수 자체는 데몬이 grant만 확인한다(`external`).
- lease는 `vault run`(MCP `run` 포함)마다 이름당 한 번 발급하고, 자식 명령이 끝나면 회수한다. vault는 SIGTERM·SIGHUP을 자식에게 넘기고 자식이 끝난 뒤 회수한다. 만료가 있는 lease는 남은 시간이 5분의 1 밑으로 내려가면 `renew`로 늘린다. 셸 훅(`vault activate`)과 `.env` 내보내기는 회수할 때가 없어 lease를 올리지 않고, provider는 `.env`에만 쓴다.
- 장부(`~/.local/state/vault/leases/<id>.json`)에는 값 없이 lease 이름, 변수, 명령, 프로세스, 만료만 적는다. `vault lease ls`가 보여 주고, `vault lease revoke <id>`는 그 실행의 자식 명령을 끝내 회수하게 한다.
- `github-app`은 앱 키로 RS256 JWT를 만들어 설치 토큰(1시간)을 받고, 끝나면 `DELETE /installation/token`으로 회수한다. `repositories`, `repository_ids`, `permissions`로 범위를 줄이고, GitHub Enterprise는 `api`.

Lua 플러그인은 모듈 테이블 하나를 돌려준다. 필요한 함수만 둔다.

```lua
local M = {}
function M.get(config, key) end            -- 문자열
function M.get_batch(config, keys) end     -- { key = 값 }, 없으면 get을 여러 번
function M.put(config, key, value) end
function M.encrypt(config, value) end      -- vault.toml에 적을 암호문
function M.test(config) end
function M.mint(config) end                -- 문자열 또는 { value, id, expires_in }
function M.renew(config, lease) end        -- { expires_in }
function M.revoke(config, lease) end
return M
```

- 헬퍼는 전역 `vault` 하나다: `vault.http{ method, url, headers, body }`(https와 이 기기 안 http만), `vault.json.encode/decode`, `vault.cmd{ "prog", "arg", stdin = "..." }`, `vault.base64.encode/decode`, `vault.log`.
- `io`, `os`, `package`, `require`, `load`, `dofile`은 없고 메모리는 64MB로 막는다.
- git 플러그인은 `raw.githubusercontent.com/<owner>/<repo>/<tag>/plugin.lua` 하나이고, 실행 중에는 내려받지 않는다. `vault plugin add owner/repo#tag`(또는 `vault plugin fetch`)가 받아 `~/.cache/vault/plugins`에 두고 SHA-256을 보여 준다. 로컬 파일은 `vault plugin link <경로>`.
- `vault plugin test <이름>`은 provider의 `test`를 부르거나 lease를 한 번 발급하고 바로 회수한다. `vault plugin put <provider> <key>`와 `vault plugin encrypt <provider>`는 값을 stdin으로 받는다.

## 7. 구현 순서

전부 만든다. 순서는 의존 관계대로다. 체감 병목 기준으로는 실행 대행(`run`, `vault.toml`) → 시크릿 입력 창(`request_secret`) → 훅 순서로 먼저 쓸 수 있게 한다(추측: 가장 자주 막히는 순서, 실제 경험에 맞게 바꾼다).

1. **데몬과 기본 읽기**: `vaultd` 소켓 프로토콜, Touch ID 잠금 해제, `vault read`, `run`, `inject`, `vault://` 참조 파서, 출력 가리기.
2. **프로젝트 파일**: `vault.toml` 스키마, 프로필, `vault set`, `vault env init`, `.env` import, `env diff`, `vault activate`(zsh, fish).
3. **팀 공유**: age provider, recipients(GitHub SSH 키), `seal`·`reseal`, age 개인키를 Vault 항목에 보관, 공유 금고.
4. **에이전트 MCP**: `vault mcp` 다섯 도구, grant와 호출자 확인, grant 키 캐시, 범위 밖 요청용 맥 승인 패널, 변형까지 지우는 마스킹, 감사 로그, `vault agent setup`, 훅·스킬.
5. **프록시와 샌드박스**: MITM 프록시, 규칙 엔진, 응답 역치환, `sandbox-exec` 프로필, 에이전트 셸 감지.
6. **모바일 승인**: 아이폰·워치 푸시 승인(CloudKit 승인 레코드와 무음 푸시), 앱의 감사 타임라인.
7. **플러그인과 lease**: provider·lease trait, Lua 런타임, `github-app` lease, shell 플러그인, `vault env mount`.

## 8. fnox에서 참고할 코드

호환은 하지 않는다. 구현할 때 아래 부분의 코드를 읽고 설계만 참고한다.

- provider 구조와 Lua provider 런타임
- 프록시: 규칙 매칭, 응답 역치환, 임시 CA 처리
- MCP: `exec` 출력 마스킹, `request_secret` 흐름
- lease: 발급 장부와 종료 시 회수
- 샌드박스: macOS `sandbox-exec` 프로필
- 셸 훅: `src/commands/hook_env.rs`(바뀐 게 없으면 바로 끝내기, `+N -M` 요약, 터미널 폭 줄이기), `src/shell/zsh.rs`(훅 등록, 중첩 셸, 종료 시 정리)

## 9. 정할 것

- grant 기본 기간: 30일 제안, `until-revoked`도 선택 가능.
- 에이전트가 쓰는 프로젝트의 기본 정책을 `exec`로 둘지 `proxy`로 둘지.

## 출처

- [fnox README](https://docs.rs/crate/fnox/latest/source/README.md), [fnox 셸 통합](https://fnox.jdx.dev/guide/shell-integration), [Lua provider](https://fnox.jdx.dev/providers/lua.html), [MCP](https://fnox.jdx.dev/guide/mcp.html), [프록시](https://fnox.jdx.dev/guide/proxy), [Bitwarden provider](https://fnox.jdx.dev/providers/bitwarden.html)
- [1Password for Agents 발표](https://1password.com/press/2026/october/1password-for-agents-trust-layer-personal-ai-agents), [1Password for AI agents 블로그](https://1password.com/blog/1password-for-ai-agents), [1Password 로컬 .env](https://developer.1password.com/docs/environments/local-env-file)
- [1Password 시크릿 참조](https://developer.1password.com/docs/cli/secret-references), [셸 플러그인](https://1password.com/blog/shell-plugins)
