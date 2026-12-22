import Foundation

// 헬퍼의 전역 단축키. 키 코드와 수식키는 Carbon 값이라 헬퍼가 그대로 RegisterEventHotKey에 넘긴다.
public struct HelperShortcut: Equatable, Sendable {
    public enum Name: String, CaseIterable, Sendable {
        case fill
        case palette
    }

    public static let command: UInt32 = 0x100
    public static let shift: UInt32 = 0x200
    public static let option: UInt32 = 0x800
    public static let control: UInt32 = 0x1000
    static let backslash: UInt32 = 0x2A

    public var key: UInt32
    public var modifiers: UInt32
    public var label: String

    public init(key: UInt32, modifiers: UInt32, label: String) {
        self.key = key
        self.modifiers = modifiers
        self.label = label
    }

    public static func standard(_ name: Name) -> HelperShortcut {
        switch name {
        case .fill: HelperShortcut(key: backslash, modifiers: command, label: "\\")
        case .palette: HelperShortcut(key: backslash, modifiers: command | option, label: "\\")
        }
    }

    public var title: String {
        var text = ""
        if modifiers & Self.control != 0 { text += "⌃" }
        if modifiers & Self.option != 0 { text += "⌥" }
        if modifiers & Self.shift != 0 { text += "⇧" }
        if modifiers & Self.command != 0 { text += "⌘" }
        let names: [UInt32: String] = [49: "Space", 36: "↩", 48: "⇥", 123: "←", 124: "→", 125: "↓", 126: "↑"]
        return text + (names[key] ?? label.uppercased())
    }

    // 수식키 없는 단축키는 그 키를 아무 데서나 못 치게 만든다.
    public var usable: Bool {
        modifiers & (Self.command | Self.control | Self.option) != 0
    }

    public init?(_ value: JSONValue?) {
        guard let value, let key = value["key"]?.number, let modifiers = value["modifiers"]?.number else { return nil }
        self.init(key: UInt32(key), modifiers: UInt32(modifiers), label: value["label"]?.string ?? "")
    }

    public var json: JSONValue {
        .object(["key": .number(Double(key)), "modifiers": .number(Double(modifiers)), "label": .string(label)])
    }

    // 꺼 둔 단축키는 null로 남고, 아직 고르지 않았으면 기본값이다.
    public static func read(_ all: JSONValue?, _ name: Name) -> HelperShortcut? {
        guard let entry = all?[name.rawValue] else { return standard(name) }
        return entry == .null ? nil : HelperShortcut(entry)
    }
}
