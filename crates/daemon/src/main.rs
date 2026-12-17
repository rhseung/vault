//! `vaultd`: 잠금 해제된 키를 메모리에만 두고 CLI, MCP, 확장의 요청을 로컬 소켓으로 받는다.
//! 설계는 `docs/developer-secrets.md` 2절에 있다.

fn main() {}

// 코어를 아직 부르지 않아도 의존 관계를 지금 정해 둔다.
use vault_core as _;
