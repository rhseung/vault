import Foundation
import VaultKit

extension ItemsModel {
    public func setVaults(_ choices: [VaultChoice], resolve: @escaping @MainActor (String) -> VaultBinding?) {
        vaults = choices
        self.resolve = resolve
        if let vault, !choices.contains(where: { $0.id == vault }) {
            open(vault: nil)
        }
    }

    // nil은 개인 금고다.
    public func open(vault id: String?) {
        guard id != vault else { return }
        if let id, let binding = resolve(id) {
            engine = binding.engine
            record = binding.record
            files = binding.files
            vault = id
        } else {
            engine = personal.engine
            record = personal.record
            files = personalFiles
            vault = nil
        }
        selection = nil
        filter = .all
        reload()
    }
}
