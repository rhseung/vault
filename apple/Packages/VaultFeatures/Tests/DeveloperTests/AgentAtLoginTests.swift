#if os(macOS)
import Foundation
import Testing
import VaultKit

@testable import Developer

@MainActor
private final class LoginState {
    var enabled = false
}

@MainActor
@Test func agentAtLoginFollowsTheService() {
    let state = LoginState()
    let model = DeveloperModel(
        agentSocket: "/tmp/vault-test/ssh-agent.sock",
        zshrc: FileManager.default.temporaryDirectory.appendingPathComponent("vault-test-zshrc-login"),
        copier: { _ in },
        loginAgent: AgentAtLogin(get: { state.enabled }, set: { state.enabled = $0 }),
        call: { _, _ in .object([:]) }
    )
    model.refresh()
    #expect(!model.agentAtLogin)
    model.setAgentAtLogin(true)
    #expect(model.agentAtLogin)
    #expect(state.enabled)
}
#endif
