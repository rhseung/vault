import Foundation
import VaultKit

extension ItemsModel {
    func generateSSHKey() {
        perform {
            let result = try engine.run("item.ssh-generate", input: SSHGenerateInput(title: "SSH 키"))
            record(result.effects)
            filter = .all
            selection = try decoder.decode(IdInput.self, from: result.output).id
            beginEditing()
        }
    }
}

private struct SSHGenerateInput: Encodable {
    let title: String
}
