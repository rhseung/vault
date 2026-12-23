#if os(macOS)
import AppKit
import AuthenticationServices
import SwiftUI
import UniformTypeIdentifiers
import VaultKit

extension ItemsModel {
    public func importFile() async {
        let panel = NSOpenPanel()
        panel.title = "가져올 파일"
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        guard await panel.begin() == .OK, let url = panel.url, let data = try? Data(contentsOf: url) else { return }
        do {
            review(try CredentialExchange.received(file: url.lastPathComponent, data: data), from: url.lastPathComponent, file: url)
        } catch CredentialExchange.FileProblem.needsPassword {
            guard let password = Self.askPassword(url.lastPathComponent) else { return }
            do {
                let received = try CredentialExchange.received(file: url.lastPathComponent, data: data, password: password)
                review(received, from: url.lastPathComponent, file: url)
            } catch {
                Self.alert(Self.importMessage(error))
            }
        } catch {
            Self.alert(Self.importMessage(error))
        }
    }

    // 시스템 화면이 받을 앱을 고르게 하고 위험을 알린다. 패스키까지 옮기는 길은 이것뿐이다.
    public func exportToApp() async {
        guard let anchor = NSApp.keyWindow ?? NSApp.windows.first else { return }
        do {
            let skipped = try await CredentialExchange.export(
                engine: personal.engine,
                anchor: anchor,
                account: "default",
                userName: NSFullUserName(),
                email: ""
            )
            if !skipped.isEmpty {
                Self.alert("\(skipped.count)개는 옮기지 못함", detail: skipped.map(\.title).joined(separator: ", "))
            }
        } catch ASAuthorizationError.canceled {
            return
        } catch {
            failure = "내보내지 못함"
        }
    }

    public func exportCSV() async {
        let alert = NSAlert()
        alert.messageText = "평문 CSV 파일을 만들까요?"
        alert.addButton(withTitle: "내보내기")
        alert.addButton(withTitle: "취소")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "Vault.csv"
        panel.allowedContentTypes = [.commaSeparatedText]
        guard await panel.begin() == .OK, let url = panel.url else { return }
        do {
            let result = try personal.engine.run("export.csv", input: EmptyInput())
            let output = try decoder.decode(CSVOutput.self, from: result.output)
            try Data(output.csv.utf8).write(to: url, options: [.atomic])
        } catch {
            failure = "내보내지 못함"
        }
    }

    static func importMessage(_ error: Error) -> String {
        switch error {
        case CredentialExchange.FileProblem.unknown: "어느 앱에서 내보낸 파일인지 알 수 없음"
        case CredentialExchange.FileProblem.wrongPassword: "파일 암호가 맞지 않음"
        default: "파일을 읽지 못함"
        }
    }

    private static func askPassword(_ name: String) -> String? {
        let alert = NSAlert()
        alert.messageText = "\(name) 암호"
        let field = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 240, height: 24))
        alert.accessoryView = field
        alert.addButton(withTitle: "열기")
        alert.addButton(withTitle: "취소")
        alert.window.initialFirstResponder = field
        return alert.runModal() == .alertFirstButtonReturn ? field.stringValue : nil
    }

    private static func alert(_ message: String, detail: String = "") {
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        alert.runModal()
    }
}

public struct ExchangeCommands: Commands {
    private let model: ItemsModel

    public init(model: ItemsModel) {
        self.model = model
    }

    public var body: some Commands {
        CommandGroup(after: .importExport) {
            Button("파일에서 가져오기…") { Task { await model.importFile() } }
            Button("다른 앱으로 내보내기…") { Task { await model.exportToApp() } }
            Button("CSV로 내보내기…") { Task { await model.exportCSV() } }
        }
    }
}

private struct EmptyInput: Encodable {}

private struct CSVOutput: Decodable {
    let csv: String
}
#endif
