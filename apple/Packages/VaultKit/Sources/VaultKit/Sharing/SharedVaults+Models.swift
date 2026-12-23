#if !os(watchOS)
import Foundation
import VaultCore

extension SharedVaults {
    public struct Member: Identifiable, Equatable {
        public let id: String
        public let fingerprint: String
        public let keys: PublicKeys
        public let hasKey: Bool
        public let isMe: Bool
        public let isOwner: Bool

        public init(id: String, fingerprint: String, keys: PublicKeys, hasKey: Bool, isMe: Bool, isOwner: Bool) {
            self.id = id
            self.fingerprint = fingerprint
            self.keys = keys
            self.hasKey = hasKey
            self.isMe = isMe
            self.isOwner = isOwner
        }
    }

    public struct Vault: Identifiable, Equatable {
        public let id: String
        public let name: String
        public let scope: VaultScope
        public let members: [Member]
        // 구성원 쪽: 금고 키 봉투가 와 있는데 아직 보낸 사람 번호를 확인하지 않았다.
        public let pendingKey: PublicKeys?
        public let isOpen: Bool

        public var isOwner: Bool { scope == .sharedByMe }

        public init(id: String, name: String, scope: VaultScope, members: [Member], pendingKey: PublicKeys?, isOpen: Bool) {
            self.id = id
            self.name = name
            self.scope = scope
            self.members = members
            self.pendingKey = pendingKey
            self.isOpen = isOpen
        }
    }
}
#endif
