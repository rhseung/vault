import Foundation
import VaultCore

// 레코드 이름은 무작위 ID이고, 값은 모두 vault-core가 만든 암호문 바이트다. CloudKit encryptedValues는 쓰지 않는다.
public enum CloudKitSchema {
    public static let container = "iCloud.me.rhseung.vault"

    // 개발 빌드와 배포 빌드는 같은 컨테이너의 다른 환경을 쓴다. 값은 빌드 구성이 Info.plist에 넣는다.
    public static let environment = Bundle.main.object(forInfoDictionaryKey: "VaultCloudEnvironment") as? String ?? "Development"

    public enum RecordType: String, CaseIterable, Sendable {
        case keyBundle = "KeyBundle"
        case recoverySlot = "RecoverySlot"
        case account = "Account"
        case item = "Item"
        case attachment = "Attachment"
        case device = "Device"
        case approval = "Approval"
        case tombstone = "Tombstone"
        case shareKey = "ShareKey"
        case member = "Member"
        case vaultInfo = "VaultInfo"
        case emergencyGrant = "EmergencyGrant"
        case emergencyRequest = "EmergencyRequest"
        case emergencyDenial = "EmergencyDenial"
        case emergencyRelease = "EmergencyRelease"

        public var fields: [String] {
            switch self {
            case .keyBundle, .recoverySlot, .device, .vaultInfo: ["layout", "sealed"]
            case .approval: ["layout", "sealed", "answer"]
            case .account, .member: ["exchangeKey", "signingKey"]
            case .shareKey: ["layout", "sealed", "fromExchangeKey", "fromSigningKey"]
            case .item: ["schema", "key", "content"]
            case .attachment: ["item", "content"]
            case .tombstone: ["deletedAt"]
            case .emergencyGrant: ["ownerExchangeKey", "ownerSigningKey", "contactExchangeKey", "contactSigningKey", "waitHours"]
            case .emergencyRequest: ["requestedAt", "signature"]
            case .emergencyDenial: ["deniedAt", "signature"]
            case .emergencyRelease: ["releasedAt", "shareURL"]
            }
        }
    }

    public static var zonePrefix: String { zoneName(vault: "") }
    public static let emergencyZonePrefix = "emergency-"

    public static func zoneName(vault: String) -> String {
        VaultCore.zoneName(vault: vault)
    }
}
