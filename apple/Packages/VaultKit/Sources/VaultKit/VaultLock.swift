import Foundation
import Observation

#if os(macOS)
import AppKit
#endif

// 잠금 상태와 자동 잠금 규칙. 시각은 바깥에서 넣어 테스트에서 시간을 흘려보낼 수 있게 한다.
@MainActor
@Observable
public final class VaultLock {
    public private(set) var isLocked = true
    public var autoLockAfter: TimeInterval
    public var lockOnSleep: Bool
    public var lockOnScreenLock: Bool

    private var lastActivity: Date
    private let now: @MainActor () -> Date
    private var observers: [NSObjectProtocol] = []

    public init(
        autoLockAfter: TimeInterval = 10 * 60,
        lockOnSleep: Bool = true,
        lockOnScreenLock: Bool = true,
        now: @escaping @MainActor () -> Date = { Date() }
    ) {
        self.autoLockAfter = autoLockAfter
        self.lockOnSleep = lockOnSleep
        self.lockOnScreenLock = lockOnScreenLock
        self.now = now
        self.lastActivity = now()
    }

    public func unlocked() {
        isLocked = false
        lastActivity = now()
    }

    public func lock() {
        isLocked = true
    }

    public func noteActivity() {
        guard !isLocked else { return }
        lastActivity = now()
    }

    public func tick() {
        guard !isLocked, autoLockAfter > 0 else { return }
        if now().timeIntervalSince(lastActivity) >= autoLockAfter {
            lock()
        }
    }

    public func systemWillSleep() {
        if lockOnSleep { lock() }
    }

    public func screenDidLock() {
        if lockOnScreenLock { lock() }
    }

    #if os(macOS)
    public func observeSystem() {
        guard observers.isEmpty else { return }
        let workspace = NSWorkspace.shared.notificationCenter
        observers.append(
            workspace.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.systemWillSleep() }
            }
        )
        observers.append(
            DistributedNotificationCenter.default().addObserver(
                forName: NSNotification.Name("com.apple.screenIsLocked"),
                object: nil,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { self?.screenDidLock() }
            }
        )
    }
    #endif
}
