<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/vault-icon-dark.svg">
    <img src="assets/brand/vault-icon-light.svg" width="128" alt="Vault">
  </picture>
</p>

# Vault

입력해야 하는 모든 비밀과 개인정보를 대신 채워 주는 자동완성 도구다. 비밀번호, 패스키, 2FA 코드, 신분증, 계좌, 카드, 주소를 Apple 기기와 브라우저에 채우고, 개발자와 AI 에이전트에게는 API 토큰과 `.env`를 값 노출 없이 주입한다.

- 동기화: iCloud(CloudKit 개인 DB), 자체 서버 없음. 종단 암호화는 기기에서, 마스터 비밀번호 없이 Face ID·Touch ID와 복구 키트
- 클라이언트: macOS, iOS, iPadOS, watchOS, Safari·Chrome·Firefox 확장, CLI `vault`
- 개발자: `vault.toml`로 `.env` 대체, `vault run`, MCP 서버, 에이전트 사전 권한(grant)

## 문서

- [제품 스펙](docs/product.md)
- [구조](docs/architecture.md)
- [개발자 시크릿과 에이전트](docs/developer-secrets.md)
- 에이전트용 안내: [AGENTS.md](AGENTS.md)

## 라이선스

[MIT](LICENSE)
