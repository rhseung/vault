import Foundation
import Testing
import VaultKit

@Test func deviceCopyUnlocksTheEngine() throws {
    let mac = VaultEngine(device: "mac")
    _ = try mac.createAccount(rootKey: Data(repeating: 7, count: 32), account: "acct")
    let copy = try mac.deviceCopy()
    try mac.lock()
    #expect(!mac.isUnlocked)
    try mac.unlockWithDeviceCopy(copy)
    #expect(mac.isUnlocked)
}

@Test func keyBundleFileRoundTrips() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let file = KeyBundleFile(directory: directory)
    #expect(try file.load() == nil)
    try file.save(Data([1, 2, 3]))
    #expect(try file.load() == Data([1, 2, 3]))
}
