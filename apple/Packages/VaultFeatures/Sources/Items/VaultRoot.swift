#if os(macOS)
import AppKit
import SwiftUI
import VaultKit
import VaultUI

// 잠겨 있으면 잠금 화면, 열려 있으면 본체 창. 자동 잠금 시계도 여기서 돌린다.
public struct VaultRoot: View {
    private let model: ItemsModel
    private let lock: VaultLock
    @State private var password = ""

    public init(model: ItemsModel, lock: VaultLock) {
        self.model = model
        self.lock = lock
    }

    public var body: some View {
        Group {
            if lock.isLocked {
                LockedView(password: $password, unlock: unlock) {
                    Button {
                        unlockWithWatch()
                    } label: {
                        Label("Apple Watch로 열기", systemImage: "applewatch")
                    }
                }
            } else {
                VaultWindow(model: model)
            }
        }
        .frame(minWidth: Tokens.Size.windowMinWidth, minHeight: Tokens.Size.windowMinHeight)
        .onChange(of: lock.isLocked) { _, locked in
            if locked {
                model.lockDown()
            } else {
                model.reload()
            }
        }
        .task {
            lock.observeSystem()
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                lock.tick()
            }
        }
    }

    private func unlock() {
        Task { @MainActor in
            if await Authenticator.confirm("금고 열기") {
                password = ""
                lock.unlocked()
            }
        }
    }

    private func unlockWithWatch() {
        Task { @MainActor in
            if await Authenticator.confirmWithWatch("금고 열기") {
                lock.unlocked()
            }
        }
    }
}

// 메뉴 막대 보조 입구. 검색해서 누르면 본체 창에서 그 항목을 연다.
public struct VaultMenuBarContent: View {
    @Bindable private var model: ItemsModel
    private let lock: VaultLock
    @Environment(\.openWindow) private var openWindow

    public init(model: ItemsModel, lock: VaultLock) {
        self.model = model
        self.lock = lock
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 2) {
            if lock.isLocked {
                Button {
                    open()
                } label: {
                    Label("금고 열기", systemImage: "lock.open")
                }
                .buttonStyle(.capsule(.primary))
            } else {
                TextField("검색", text: $model.query)
                    .textFieldStyle(.roundedBorder)
                ForEach(model.items.prefix(8)) { item in
                    Button {
                        model.selection = item.id
                        open()
                    } label: {
                        ListRow(item.title, subtitle: item.subtitle) {
                            ItemIcon(type: item.type, title: item.title)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(Tokens.Space.grid * 3)
        .frame(width: 300)
    }

    private func open() {
        openWindow(id: "main")
        NSApp.activate()
    }
}

public struct VaultSettings: View {
    @AppStorage("showsMenuBarExtra") private var showsMenuBarExtra = true
    @Bindable private var lock: VaultLock

    public init(lock: VaultLock) {
        self.lock = lock
    }

    public var body: some View {
        Form {
            Toggle("메뉴 막대에 표시", isOn: $showsMenuBarExtra)
            Picker("자동 잠금", selection: $lock.autoLockAfter) {
                Text("1분").tag(TimeInterval(60))
                Text("5분").tag(TimeInterval(5 * 60))
                Text("10분").tag(TimeInterval(10 * 60))
                Text("1시간").tag(TimeInterval(60 * 60))
                Text("안 함").tag(TimeInterval(0))
            }
            Toggle("잠자기 때 잠그기", isOn: $lock.lockOnSleep)
            Toggle("화면 잠금 때 잠그기", isOn: $lock.lockOnScreenLock)
        }
        .formStyle(.grouped)
        .frame(width: 380)
    }
}
#endif
