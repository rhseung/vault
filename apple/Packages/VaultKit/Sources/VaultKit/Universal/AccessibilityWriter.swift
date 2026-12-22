#if os(macOS)
import AppKit
import ApplicationServices
import Carbon.HIToolbox

// 맨 앞 앱의 포커스된 칸을 AX로 읽고 세 방법(AX 값 쓰기, 키 입력, 붙여넣기)으로 채운다.
@MainActor
public final class AccessibilityWriter: FieldWriter {
    private static let chromiumApps: Set<String> = [
        "com.google.Chrome", "com.google.Chrome.canary", "com.microsoft.edgemac", "com.brave.Browser",
        "company.thebrowser.Browser", "com.vivaldi.Vivaldi", "com.operasoftware.Opera",
    ]
    private static let searchLimit = 600

    private var focused: AXUIElement?
    private var app: String?
    // 아이디 → Tab → 비밀번호로 채울 두 칸
    private var pair: (username: AXUIElement, password: AXUIElement)?
    private let pasteboard: NSPasteboard

    public init(pasteboard: NSPasteboard = .general) {
        self.pasteboard = pasteboard
    }

    public static var isTrusted: Bool { AXIsProcessTrusted() }

    public static func askForTrust() {
        _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary)
    }

    public func read() -> FocusContext? {
        guard let running = NSWorkspace.shared.frontmostApplication, let bundle = running.bundleIdentifier else { return nil }
        let app = AXUIElementCreateApplication(running.processIdentifier)
        let electron = Self.isElectron(running)
        if electron || Self.chromiumApps.contains(bundle) {
            // Chromium·Electron은 이 값을 켜야 AX 트리를 연다.
            AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        }
        let element: AXUIElement? = attribute(app, kAXFocusedUIElementAttribute)
        guard let element else { return nil }
        focused = element
        self.app = bundle
        pair = nil
        let window: AXUIElement? = attribute(app, kAXFocusedWindowAttribute)
        let secure = Self.isSecure(element)
        var context = FocusContext(
            app: bundle,
            appName: running.localizedName ?? "",
            windowTitle: window.flatMap { attribute($0, kAXTitleAttribute) } ?? "",
            secure: secure,
            label: label(of: element),
            secureInput: IsSecureEventInputEnabled(),
            electron: electron || Self.chromiumApps.contains(bundle)
        )
        if let window {
            let fields = textFields(in: window)
            let index = fields.firstIndex { CFEqual($0, element) }
            if secure {
                if let username = fields[..<(index ?? fields.endIndex)].last(where: { !Self.isSecure($0) }) {
                    pair = (username, element)
                }
                context.usernameNearby = pair != nil
            } else if let index, let password = fields[(index + 1)...].first(where: { Self.isSecure($0) }) {
                pair = (element, password)
                context.passwordNearby = true
            }
            context.url = url(in: window)
        }
        return context
    }

    public func stillFocused(on context: FocusContext) -> Bool {
        guard let focused, app == context.app,
            let running = NSWorkspace.shared.frontmostApplication, running.bundleIdentifier == context.app
        else { return false }
        let axApp = AXUIElementCreateApplication(running.processIdentifier)
        guard let now: AXUIElement = attribute(axApp, kAXFocusedUIElementAttribute), CFEqual(now, focused),
            label(of: now) == context.label
        else { return false }
        guard context.url != nil else { return true }
        let window: AXUIElement? = attribute(axApp, kAXFocusedWindowAttribute)
        return window.flatMap { url(in: $0) } == context.url
    }

    public func fill(_ steps: [FillStep], with method: FillMethod) -> Bool {
        if method == .terminal {
            guard let app, let terminal = TerminalInput(bundle: app), let value = steps.last?.value else { return false }
            return terminal.send(value)
        }
        guard let focused else { return false }
        let targets = targets(for: steps, focused: focused)
        guard targets.count == steps.count else { return false }
        let before = targets.map(length)
        guard write(steps, into: targets, with: method) else { return false }
        // 키 입력은 비동기로 들어가므로 잠깐 기다렸다 읽는다.
        if method != .ax { RunLoop.current.run(until: Date().addingTimeInterval(0.25)) }
        let after = targets.map(length)
        return zip(before, after).allSatisfy { $0 != $1 } || zip(steps, after).allSatisfy { $0.value.count == $1 }
    }

    private func write(_ steps: [FillStep], into targets: [AXUIElement], with method: FillMethod) -> Bool {
        switch method {
        case .ax:
            return zip(steps, targets).allSatisfy { step, element in
                AXUIElementSetAttributeValue(element, kAXValueAttribute as CFString, step.value as CFString) == .success
            }
        case .keys:
            if IsSecureEventInputEnabled() { return false }
            focus(targets[0])
            steps.forEach { step in
                type(step.value)
                if step.tabAfter { press(CGKeyCode(kVK_Tab)) }
            }
        case .terminal:
            return false
        case .paste:
            focus(targets[0])
            steps.forEach { step in
                paste(step.value)
                if step.tabAfter { press(CGKeyCode(kVK_Tab)) }
            }
        }
        return true
    }

    private func targets(for steps: [FillStep], focused: AXUIElement) -> [AXUIElement] {
        guard steps.count == 2 else { return [focused] }
        guard let pair else { return [] }
        return [pair.username, pair.password]
    }

    private func length(_ element: AXUIElement) -> Int {
        var count: CFTypeRef?
        if AXUIElementCopyAttributeValue(element, kAXNumberOfCharactersAttribute as CFString, &count) == .success,
            let count = count as? Int
        {
            return count
        }
        let value: String? = attribute(element, kAXValueAttribute)
        return value?.count ?? 0
    }

    private func focus(_ element: AXUIElement) {
        AXUIElementSetAttributeValue(element, kAXFocusedAttribute as CFString, kCFBooleanTrue)
    }

    private func type(_ text: String) {
        let source = CGEventSource(stateID: .hidSystemState)
        for unit in text.utf16 {
            var character = unit
            for down in [true, false] {
                let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down)
                event?.keyboardSetUnicodeString(stringLength: 1, unicodeString: &character)
                event?.post(tap: .cghidEventTap)
            }
        }
    }

    private func press(_ key: CGKeyCode, flags: CGEventFlags = []) {
        let source = CGEventSource(stateID: .hidSystemState)
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: key, keyDown: down)
            event?.flags = flags
            event?.post(tap: .cghidEventTap)
        }
    }

    // 붙여 넣은 뒤 원래 클립보드를 되돌린다. 값에는 숨김 표시를 붙여 클립보드 기록 앱이 남기지 않게 한다.
    private func paste(_ text: String) {
        let items = pasteboard.pasteboardItems ?? []
        let saved = items.map { item in
            item.types.reduce(into: [NSPasteboard.PasteboardType: Data]()) { out, type in
                out[type] = item.data(forType: type)
            }
        }
        pasteboard.clearContents()
        let item = NSPasteboardItem()
        item.setString(text, forType: .string)
        item.setData(Data(), forType: Clipboard.concealedType)
        pasteboard.writeObjects([item])
        press(CGKeyCode(kVK_ANSI_V), flags: .maskCommand)
        RunLoop.current.run(until: Date().addingTimeInterval(0.15))
        pasteboard.clearContents()
        pasteboard.writeObjects(
            saved.map { types in
                let restored = NSPasteboardItem()
                for (type, data) in types { restored.setData(data, forType: type) }
                return restored
            })
    }

    private func label(of element: AXUIElement) -> String {
        var parts: [String] = []
        for name in [kAXTitleAttribute, kAXPlaceholderValueAttribute, kAXDescriptionAttribute, kAXHelpAttribute] {
            if let text: String = attribute(element, name), !text.isEmpty { parts.append(text) }
        }
        if let title: AXUIElement = attribute(element, kAXTitleUIElementAttribute), let text: String = attribute(title, kAXValueAttribute) {
            parts.append(text)
        }
        return parts.joined(separator: " ")
    }

    // 화면 순서대로 읽으려고 깊이 우선으로 돈다.
    private func textFields(in root: AXUIElement) -> [AXUIElement] {
        var out: [AXUIElement] = []
        var stack: [AXUIElement] = [root]
        var seen = 0
        while let element = stack.popLast(), seen < Self.searchLimit {
            seen += 1
            let role: String? = attribute(element, kAXRoleAttribute)
            if role == kAXTextFieldRole || Self.isSecure(element) {
                out.append(element)
                continue
            }
            let children: [AXUIElement]? = attribute(element, kAXChildrenAttribute)
            stack.append(contentsOf: (children ?? []).reversed())
        }
        return out
    }

    private func url(in window: AXUIElement) -> String? {
        var queue: [AXUIElement] = [window]
        var seen = 0
        while !queue.isEmpty, seen < Self.searchLimit {
            let element = queue.removeFirst()
            seen += 1
            if let role: String = attribute(element, kAXRoleAttribute), role == "AXWebArea" {
                let url: URL? = attribute(element, kAXURLAttribute)
                return url?.absoluteString
            }
            let children: [AXUIElement]? = attribute(element, kAXChildrenAttribute)
            queue.append(contentsOf: children ?? [])
        }
        return nil
    }

    private static func isSecure(_ element: AXUIElement) -> Bool {
        var value: CFTypeRef?
        AXUIElementCopyAttributeValue(element, kAXSubroleAttribute as CFString, &value)
        return (value as? String) == kAXSecureTextFieldSubrole
    }

    private static func isElectron(_ app: NSRunningApplication) -> Bool {
        guard let bundle = app.bundleURL else { return false }
        let framework = bundle.appendingPathComponent("Contents/Frameworks/Electron Framework.framework")
        return FileManager.default.fileExists(atPath: framework.path)
    }

    private func attribute<T>(_ element: AXUIElement, _ name: String) -> T? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return value as? T
    }
}
#endif
