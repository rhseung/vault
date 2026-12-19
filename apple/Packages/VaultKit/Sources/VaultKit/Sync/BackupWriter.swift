#if os(macOS)
import Foundation
import VaultCore

// Apple 계정을 잃었을 때를 위해 맥 앱이 사용자가 고른 폴더(외장 디스크 등)에 정기적으로 쓴다.
// 파일 안은 CloudKit에 올리는 것과 같은 암호문이라 루트 키나 복구 키 없이는 못 연다.
public struct BackupWriter: Sendable {
    public static let fileExtension = "vaultbackup"

    let folder: URL
    let keep: Int

    public init(folder: URL, keep: Int = 10) {
        self.folder = folder
        self.keep = max(1, keep)
    }

    @discardableResult
    public func write(engine: VaultEngine, rootKey: Data, account: String, recoverySlot: Data?, now: Date = .now) throws -> URL {
        let bytes = try engine.core.exportBackup(
            rootKey: rootKey,
            account: account,
            recoverySlot: recoverySlot,
            nowMs: UInt64(now.timeIntervalSince1970 * 1000)
        )
        let url = folder.appendingPathComponent("Vault \(Self.stamp(now)).\(Self.fileExtension)")
        try bytes.write(to: url, options: [.atomic])
        try prune()
        return url
    }

    public func backups() throws -> [URL] {
        try FileManager.default
            .contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == Self.fileExtension }
            .sorted { $0.lastPathComponent > $1.lastPathComponent }
    }

    private func prune() throws {
        for old in try backups().dropFirst(keep) {
            try FileManager.default.removeItem(at: old)
        }
    }

    private static func stamp(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = .current
        formatter.dateFormat = "yyyy-MM-dd HHmmss"
        return formatter.string(from: date)
    }
}
#endif
