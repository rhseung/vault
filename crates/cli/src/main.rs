//! `vault` CLI. 값을 들고 있지 않고 `vaultd`에 요청만 보낸다.
//! 명령과 에이전트 규칙은 `docs/developer-secrets.md` 4절에 있다.

fn main() {}

// 코어를 아직 부르지 않아도 의존 관계를 지금 정해 둔다.
use vault_core as _;
