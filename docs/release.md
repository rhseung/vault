# 배포

main에 앱 코드가 머지되면 `.github/workflows/release.yml`이 새 빌드를 만들어 기기까지 보낸다.

|          | 맥                                                           | iPhone, iPad, Apple Watch               |
| -------- | ------------------------------------------------------------ | --------------------------------------- |
| 받는 곳  | [GitHub Releases](https://github.com/rhseung/vault/releases) | TestFlight 내부 테스트                  |
| 서명     | Developer ID, 공증                                           | Apple Distribution(Xcode 클라우드 서명) |
| 업데이트 | Sparkle이 한 시간마다 확인해 받는다                          | TestFlight 자동 업데이트                |
| CloudKit | 운영 환경                                                    | 운영 환경                               |

- 버전은 `apple/project.yml`의 `MARKETING_VERSION`, 빌드 번호는 `<실행 번호>.<재시도 번호>`다. 태그는 `v1.0-123.1` 꼴이다.
- 배포 중에 여러 번 머지되면 마지막 커밋만 이어서 배포한다.
- 암호화 수출 신고는 "서류 면제"(`ITSAppUsesNonExemptEncryption: false`)로 한다. 프랑스 App Store에 내게 되면 프랑스 신고서를 올리고 이 값을 바꾼다.
- 릴리스 노트는 지난 릴리스 뒤에 머지된 PR의 `## 패치 노트`를 모은 것이다.
- 맥 앱은 받은 업데이트를 앱과 `vaultd`가 모두 잠겨 있을 때 설치한다. 바로 설치하려면 앱 메뉴의 "업데이트하고 다시 시작"을 누른다. 새 버전이 처음 뜰 때 `vaultd`와 자동완성 헬퍼도 새것으로 다시 띄운다.
- CLI는 `Vault.app/Contents/Helpers/vault`에 들어 있다. 한 번 링크해 두면 앱과 함께 업데이트된다: `sudo ln -sf /Applications/Vault.app/Contents/Helpers/vault /usr/local/bin/vault`

## 처음 한 번

Apple Developer Program 계정 소유자가 맥에서 한다.

1. **App Store Connect API 키**: [사용자 및 액세스 > 통합](https://appstoreconnect.apple.com/access/integrations/api)에서 Admin 권한의 팀 키를 만들고 `.p8`을 받는다. 클라우드 서명은 Admin 키만 쓸 수 있다. 같은 화면의 Issuer ID도 필요하다.
2. **인증서**: Xcode > Settings > Accounts > Manage Certificates에서 Developer ID Application을 만든다. 키체인 접근에서 Developer ID Application과 Apple Development를 함께 골라 `.p12` 하나로 내보낸다. Developer ID는 API 키로 클라우드 서명을 할 수 없어서([Apple 포럼](https://developer.apple.com/forums/thread/776036)) 인증서를 직접 넣는다.
3. **앱 레코드**: [App Store Connect](https://appstoreconnect.apple.com/apps)에서 iOS 앱을 새로 만든다. 번들 ID는 `me.rhseung.vault`다. TestFlight 탭에서 내부 테스트 그룹을 만들고 "자동 배포 활성화"를 켠다.
4. **시크릿**: 아래를 돌린다. 키와 인증서를 확인하고, 업데이트 서명 키를 만들고, CloudKit 개발 환경에 스키마를 올리고, 전부 GitHub의 `release` 환경에 넣은 뒤 자동 배포를 켠다.

   ```sh
   scripts/setup-release ~/Downloads/AuthKey_XXXX.p8 <Issuer ID> ~/Desktop/vault.p12
   ```

5. **CloudKit 운영 환경**: [CloudKit 콘솔](https://icloud.developer.apple.com/dashboard/)에서 Deploy Schema Changes를 누른다. 운영 환경에는 새 레코드 타입이 저절로 생기지 않는다.
6. `.p8`과 `.p12`를 지운다.

쓰던 금고가 있으면 맥에서 배포판을 먼저 열어 잠금을 푼다. 그때 개발 환경에 있던 금고가 운영 환경으로 올라간다. iPhone에서 먼저 "새 금고 만들기"를 누르면 안 된다.

## 키

- 시크릿은 `release` 환경에만 있고 main에서 도는 작업만 읽는다.
- 업데이트 서명 키(Sparkle EdDSA)는 맥 로그인 키체인의 "Vault 업데이트 서명 키"에도 있다. 잃어버리면 이미 깔린 앱은 업데이트를 받지 못해 직접 다시 설치해야 한다. 새어 나가면 가짜 업데이트를 만들 수 있다.
- 맥 앱은 appcast와 앱 파일의 서명을 모두 확인한다(`SURequireSignedFeed`, `SUVerifyUpdateBeforeExtraction`).
- 배포를 멈추려면 저장소 변수 `RELEASE_ENABLED`를 `false`로 바꾼다.

## CloudKit 스키마

레코드 타입이나 필드를 더하면 `apple/CloudKit/schema.ckdb`를 같은 PR에서 고치고, `scripts/setup-release`와 같은 `cktool import-schema`로 개발 환경에 올린 뒤 콘솔에서 운영 환경으로 보낸다. 운영 환경에 올린 타입과 필드는 지울 수 없다.

Xcode에서 돌리는 디버그 빌드는 개발 환경을, 배포 빌드는 운영 환경을 쓴다. 둘은 동기화되지 않는다.
