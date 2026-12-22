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
    public var autoLockAfter: TimeInterval {
        didSet { store?.set(autoLockAfter, forKey: Keys.autoLockAfter) }
    }
    public var lockOnSleep: Bool {
        didSet { store?.set(lockOnSleep, forKey: Keys.lockOnSleep) }
    }
    public var lockOnScreenLock: Bool {
        didSet { store?.set(lockOnScreenLock, forKey: Keys.lockOnScreenLock) }
    }

    private var lastActivity: Date
    private let now: @MainActor () -> Date
    private let idleTime: @MainActor () -> TimeInterval?
    private let store: UserDefaults?
    private var observers: [NSObjectProtocol] = []
    private var lockHandlers: [@MainActor () -> Void] = []

    private enum Keys {
        static let autoLockAfter = "autoLockAfter"
        static let lockOnSleep = "lockOnSleep"
        static let lockOnScreenLock = "lockOnScreenLock"
    }

    public init(
        autoLockAfter: TimeInterval = 10 * 60,
        lockOnSleep: Bool = true,
        lockOnScreenLock: Bool = true,
        store: UserDefaults? = nil,
        now: @escaping @MainActor () -> Date = { Date() },
        idleTime: @escaping @MainActor () -> TimeInterval? = { nil }
    ) {
        self.autoLockAfter = store?.object(forKey: Keys.autoLockAfter) as? TimeInterval ?? autoLockAfter
        self.lockOnSleep = store?.object(forKey: Keys.lockOnSleep) as? Bool ?? lockOnSleep
        self.lockOnScreenLock = store?.object(forKey: Keys.lockOnScreenLock) as? Bool ?? lockOnScreenLock
        self.store = store
        self.idleTime = idleTime
        self.now = now
        self.lastActivity = now()
    }

    // 창이 닫혀 있어도 잠그면 엔진 키와 화면의 평문을 같이 지워야 하므로 잠금 쪽에서 부른다.
    public func whenLocked(_ handler: @escaping @MainActor () -> Void) {
        lockHandlers.append(handler)
    }

    public func unlocked() {
        isLocked = false
        lastActivity = now()
    }

    public func lock() {
        guard !isLocked else { return }
        isLocked = true
        for handler in lockHandlers { handler() }
    }

    public func noteActivity() {
        guard !isLocked else { return }
        lastActivity = now()
    }

    public func tick() {
        guard !isLocked, autoLockAfter > 0 else { return }
        if let idle = idleTime() {
            lastActivity = max(lastActivity, now().addingTimeInterval(-idle))
        }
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
    // 앱 창만이 아니라 맥 전체에서 마지막으로 키보드나 마우스를 쓴 뒤 지난 시간.
    public static func systemIdleTime() -> TimeInterval? {
        guard let any = CGEventType(rawValue: ~0) else { return nil }
        return CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: any)
    }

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
