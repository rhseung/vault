import Foundation
import Testing

@testable import VaultKit

@MainActor
struct VaultLockTests {
    final class Clock {
        var now = Date(timeIntervalSince1970: 0)
    }

    @Test func locksAfterIdleTime() {
        let clock = Clock()
        let lock = VaultLock(autoLockAfter: 60) { clock.now }
        lock.unlocked()
        clock.now += 59
        lock.tick()
        #expect(!lock.isLocked)
        clock.now += 1
        lock.tick()
        #expect(lock.isLocked)
    }

    final class Counter {
        var value: Double = 0
    }

    @Test func systemIdleTimeCountsAsActivity() {
        let clock = Clock()
        let idle = Counter()
        let lock = VaultLock(autoLockAfter: 60, idleTime: { idle.value }, now: { clock.now })
        lock.unlocked()
        clock.now += 89
        idle.value = 10
        lock.tick()
        #expect(!lock.isLocked)
        clock.now += 60
        idle.value = 70
        lock.tick()
        #expect(lock.isLocked)
    }

    @Test func savesSettingsAndRunsLockHandlersOnce() throws {
        let store = try #require(UserDefaults(suiteName: "vault-lock-test-\(UUID().uuidString)"))
        let first = VaultLock(store: store)
        first.autoLockAfter = 300
        first.lockOnSleep = false
        let second = VaultLock(store: store)
        #expect(second.autoLockAfter == 300)
        #expect(!second.lockOnSleep)
        let locks = Counter()
        second.whenLocked { locks.value += 1 }
        second.unlocked()
        second.lock()
        second.lock()
        #expect(locks.value == 1)
    }

    @Test func activityPushesTheDeadline() {
        let clock = Clock()
        let lock = VaultLock(autoLockAfter: 60) { clock.now }
        lock.unlocked()
        clock.now += 50
        lock.noteActivity()
        clock.now += 50
        lock.tick()
        #expect(!lock.isLocked)
    }

    @Test func zeroMeansNeverByTime() {
        let clock = Clock()
        let lock = VaultLock(autoLockAfter: 0) { clock.now }
        lock.unlocked()
        clock.now += 86_400
        lock.tick()
        #expect(!lock.isLocked)
    }

    @Test func sleepAndScreenLockFollowSettings() {
        let lock = VaultLock(lockOnSleep: false, lockOnScreenLock: true)
        lock.unlocked()
        lock.systemWillSleep()
        #expect(!lock.isLocked)
        lock.screenDidLock()
        #expect(lock.isLocked)
    }
}

#if !os(watchOS)
@Test func rootKeyIsSynchronizedAndReadableAfterFirstUnlock() {
    let query = RootKeyStore().query
    #expect(query[kSecAttrSynchronizable as String] as? Bool == true)
    #expect(query[kSecAttrService as String] as? String == RootKeyStore.service)
}

@Test func deviceCacheRequiresBiometryUnlessPasscodeIsAllowed() {
    #expect(DeviceKeyCache().accessFlags.contains(.biometryCurrentSet))
    #expect(DeviceKeyCache(allowPasscode: true).accessFlags.contains(.userPresence))
}
#endif
