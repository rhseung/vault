#if os(macOS)
import AppKit
import Testing

@testable import VaultKit

@MainActor
struct ClipboardTests {
    private let board = NSPasteboard(name: NSPasteboard.Name("vault.tests.\(UUID().uuidString)"))

    @Test func marksConcealedValues() {
        let clipboard = Clipboard(board: board, lifetime: .seconds(60))
        clipboard.copy("hunter2", concealed: true)
        #expect(board.string(forType: .string) == "hunter2")
        #expect(board.types?.contains(Clipboard.concealedType) == true)
    }

    @Test func leavesPlainValuesUnmarked() {
        let clipboard = Clipboard(board: board, lifetime: .seconds(60))
        clipboard.copy("octo", concealed: false)
        #expect(board.types?.contains(Clipboard.concealedType) == false)
    }

    @Test func clearsConcealedValuesAfterTheLifetime() async throws {
        let clipboard = Clipboard(board: board, lifetime: .milliseconds(50))
        clipboard.copy("hunter2", concealed: true)
        try await Task.sleep(for: .milliseconds(400))
        #expect(board.string(forType: .string) == nil)
    }

    @Test func keepsWhateverWasCopiedAfterwards() async throws {
        let clipboard = Clipboard(board: board, lifetime: .milliseconds(50))
        clipboard.copy("hunter2", concealed: true)
        board.clearContents()
        board.setString("mine", forType: .string)
        try await Task.sleep(for: .milliseconds(400))
        #expect(board.string(forType: .string) == "mine")
    }
}
#endif
