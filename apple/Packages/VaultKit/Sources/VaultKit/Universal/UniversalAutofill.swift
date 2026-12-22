#if os(macOS)
import Foundation

public struct FocusContext: Sendable, Equatable {
    public var app: String
    public var appName: String
    public var url: String?
    public var windowTitle: String
    public var secure: Bool
    public var label: String
    public var usernameNearby: Bool
    public var passwordNearby: Bool
    public var secureInput: Bool
    public var electron: Bool

    public init(
        app: String,
        appName: String = "",
        url: String? = nil,
        windowTitle: String = "",
        secure: Bool = false,
        label: String = "",
        usernameNearby: Bool = false,
        passwordNearby: Bool = false,
        secureInput: Bool = false,
        electron: Bool = false
    ) {
        self.app = app
        self.appName = appName
        self.url = url
        self.windowTitle = windowTitle
        self.secure = secure
        self.label = label
        self.usernameNearby = usernameNearby
        self.passwordNearby = passwordNearby
        self.secureInput = secureInput
        self.electron = electron
    }

    func json(recent: String?) -> JSONValue {
        var object: [String: JSONValue] = [
            "app": .string(app),
            "app_name": .string(appName),
            "window_title": .string(windowTitle),
            "focus": .object([
                "secure": .bool(secure),
                "label": .string(label),
                "username_nearby": .bool(usernameNearby),
                "password_nearby": .bool(passwordNearby),
            ]),
            "secure_input": .bool(secureInput),
            "electron": .bool(electron),
        ]
        if let url { object["url"] = .string(url) }
        if let recent { object["recent"] = .string(recent) }
        return .object(object)
    }
}

public enum FillMethod: String, Sendable, CaseIterable {
    case ax
    case keys
    case paste
    case terminal
}

public struct FillStep: Sendable, Equatable {
    public let field: String
    public let value: String
    public let tabAfter: Bool

    public init(field: String, value: String, tabAfter: Bool) {
        self.field = field
        self.value = value
        self.tabAfter = tabAfter
    }
}

public struct FillCandidate: Sendable, Equatable, Identifiable {
    public let id: String
    public let title: String
    public let subtitle: String
    public let reason: String

    public init(id: String, title: String, subtitle: String, reason: String) {
        self.id = id
        self.title = title
        self.subtitle = subtitle
        self.reason = reason
    }
}

public struct FillPlan: Sendable, Equatable {
    // values 요청에 그대로 돌려줄 채울 내용(fill, kind)
    public let fill: [String: JSONValue]
    public let candidates: [FillCandidate]
    public let direct: Bool
    public let askToLink: Bool
    public let methods: [FillMethod]
    public let manualAccessibility: Bool

    init(_ json: JSONValue) {
        var fill: [String: JSONValue] = [:]
        for key in ["fill", "kind", "field"] {
            if let value = json[key] { fill[key] = value }
        }
        self.fill = fill
        candidates = (json["candidates"]?.array ?? []).map { candidate in
            FillCandidate(
                id: candidate["item"]?.string ?? "",
                title: candidate["title"]?.string ?? "",
                subtitle: candidate["subtitle"]?.string ?? "",
                reason: candidate["reason"]?.string ?? ""
            )
        }
        direct = json["direct"] == .bool(true)
        askToLink = json["ask_to_link"] == .bool(true)
        methods = json["methods"]?.strings.compactMap(FillMethod.init(rawValue:)) ?? FillMethod.allCases
        manualAccessibility = json["manual_accessibility"] == .bool(true)
    }

    public var isCode: Bool { fill["fill"]?.string == "one-time-code" }

    // 팔레트에서 고른 채우기. 방법은 기억된 것 없이 기본 순서로 해 본다.
    public static func manual(_ fill: [String: JSONValue]) -> FillPlan {
        FillPlan(.object(fill))
    }
}

public enum FillOutcome: Sendable, Equatable {
    case filled(FillMethod)
    // 셋 다 실패해 숨김 클립보드에 넣었다. ⌘V로 붙여 넣으면 된다.
    case copied
    case failed(String)
}

public protocol DaemonCalling: Sendable {
    func call(_ op: String, input: JSONValue) async throws -> JSONValue
    func callApproved(_ op: String, input: JSONValue, timeout: Duration) async throws -> JSONValue
}

extension DaemonClient: DaemonCalling {}

// 방법마다 값을 넣은 뒤 칸을 다시 읽어 실제로 바뀌었는지까지 확인하고 결과를 돌려준다.
@MainActor
public protocol FieldWriter: AnyObject {
    func fill(_ steps: [FillStep], with method: FillMethod) -> Bool
    func stillFocused(on context: FocusContext) -> Bool
}

@MainActor
public final class UniversalAutofill {
    // 로그인한 뒤 이 시간 안에 다시 누르면 같은 항목의 2FA 코드를 채운다.
    nonisolated static let recentWindow: Duration = .seconds(300)

    private let daemon: DaemonCalling
    private let writer: FieldWriter
    private let copy: (String) -> Void
    private let now: () -> ContinuousClock.Instant
    private var recent: [String: (item: String, at: ContinuousClock.Instant)] = [:]

    public init(
        daemon: DaemonCalling,
        writer: FieldWriter,
        copy: @escaping (String) -> Void = { Clipboard.shared.copy($0, concealed: true) },
        now: @escaping () -> ContinuousClock.Instant = { ContinuousClock.now }
    ) {
        self.daemon = daemon
        self.writer = writer
        self.copy = copy
        self.now = now
    }

    public func plan(_ context: FocusContext) async throws -> FillPlan {
        let recentItem = recent[context.app].flatMap { entry in
            now() - entry.at < Self.recentWindow ? entry.item : nil
        }
        return FillPlan(try await daemon.call("autofill.universal-plan", input: context.json(recent: recentItem)))
    }

    public func fill(_ context: FocusContext, plan: FillPlan, item: String, link: Bool) async -> FillOutcome {
        var input = plan.fill
        input["item"] = .string(item)
        let steps: [FillStep]
        do {
            let values = try await daemon.callApproved("autofill.universal-values", input: .object(input), timeout: .seconds(120))
            steps = (values["steps"]?.array ?? []).map { step in
                FillStep(
                    field: step["field"]?.string ?? "",
                    value: step["value"]?.string ?? "",
                    tabAfter: step["then"]?.string == "tab"
                )
            }
        } catch {
            return .failed(String(describing: error))
        }
        guard !steps.isEmpty else { return .failed("nothing to fill") }
        // 승인을 기다리는 동안 다른 앱이나 칸으로 옮겼으면 키 입력과 붙여넣기가 엉뚱한 곳에 값을 보낸다.
        guard writer.stillFocused(on: context) else { return .failed("focus moved") }

        var outcome = FillOutcome.copied
        for method in plan.methods {
            let worked = writer.fill(steps, with: method)
            await report(context.app, method: method, ok: worked, item: item, link: link && worked)
            if worked {
                outcome = .filled(method)
                break
            }
        }
        if outcome == .copied, let last = steps.last {
            copy(last.value)
            if link { await report(context.app, method: nil, ok: false, item: item, link: true) }
        }
        if !plan.isCode { recent[context.app] = (item, now()) }
        return outcome
    }

    private func report(_ app: String, method: FillMethod?, ok: Bool, item: String, link: Bool) async {
        var input: [String: JSONValue] = ["app": .string(app), "ok": .bool(ok), "item": .string(item), "link": .bool(link)]
        if let method { input["method"] = .string(method.rawValue) }
        _ = try? await daemon.call("autofill.universal-result", input: .object(input))
    }
}
#endif
