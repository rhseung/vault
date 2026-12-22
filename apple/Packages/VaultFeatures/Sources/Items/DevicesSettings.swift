import SwiftUI
import VaultKit
import VaultUI

struct DeviceEntry: Decodable, Identifiable, Equatable {
    let id: String
    let name: String
    let kind: String
    let seenMs: Double
    let current: Bool
}

extension ItemsModel {
    func devices() -> [DeviceEntry] {
        struct Output: Decodable { let devices: [DeviceEntry] }
        guard let result = try? personal.engine.run("device.list", input: EmptyInput()) else { return [] }
        return (try? decoder.decode(Output.self, from: result.output).devices) ?? []
    }

    func removeDevice(_ id: String) throws {
        let result = try personal.engine.run("device.remove", input: DeviceID(id: id))
        personal.record(result.effects)
    }
}

private struct EmptyInput: Encodable {}

private struct DeviceID: Encodable {
    let id: String
}

public struct DevicesSettings: View {
    private let model: ItemsModel
    private let rotate: @MainActor () async throws -> Void
    @State private var devices: [DeviceEntry] = []
    @State private var removing: DeviceEntry?
    @State private var working = false
    @State private var failure: String?

    public init(model: ItemsModel, rotate: @escaping @MainActor () async throws -> Void) {
        self.model = model
        self.rotate = rotate
    }

    public var body: some View {
        DevicesList(devices: devices, working: working) { removing = $0 }
            .task { devices = model.devices() }
            .confirmationDialog(
                "\(removing?.name ?? "")을 뺄까요?",
                isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })
            ) {
                Button("빼고 금고 키 바꾸기", role: .destructive) {
                    if let removing { remove(removing) }
                }
            }
            .alert(failure ?? "", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
                Button("확인", role: .cancel) {}
            }
    }

    private func remove(_ device: DeviceEntry) {
        Task { @MainActor in
            working = true
            defer { working = false }
            do {
                try model.removeDevice(device.id)
                try await rotate()
            } catch {
                failure = "\(device.name)을 빼지 못함"
            }
            devices = model.devices()
        }
    }
}

struct DevicesList: View {
    let devices: [DeviceEntry]
    let working: Bool
    let remove: (DeviceEntry) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            FieldGroup {
                if devices.isEmpty {
                    FieldRow("기기") {
                        Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
                ForEach(devices) { device in
                    FieldRow(device.name, text: lastSeen(device)) {
                        if !device.current {
                            Button("빼기") { remove(device) }
                                .buttonStyle(.capsule(.destructive))
                                .disabled(working)
                        }
                    }
                }
            }
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 420, alignment: .topLeading)
    }

    private func lastSeen(_ device: DeviceEntry) -> String {
        if device.current { return "이 기기" }
        let date = Date(timeIntervalSince1970: device.seenMs / 1000)
        return date.formatted(.dateTime.locale(Locale(identifier: "ko_KR")).year().month().day())
    }
}
