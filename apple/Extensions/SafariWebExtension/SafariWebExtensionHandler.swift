import Foundation
import SafariServices
import VaultKit

final class SafariWebExtensionHandler: NSObject, NSExtensionRequestHandling {
    private let bridge = BrowserBridge()

    func beginRequest(with context: NSExtensionContext) {
        let item = context.inputItems.first as? NSExtensionItem
        let message = item?.userInfo?[SFExtensionMessageKey] ?? [:]
        let data = (try? JSONSerialization.data(withJSONObject: message)) ?? Data("{}".utf8)
        let reply = bridge.handle(data)
        let response = NSExtensionItem()
        response.userInfo = [SFExtensionMessageKey: (try? JSONSerialization.jsonObject(with: reply)) ?? [:]]
        context.completeRequest(returningItems: [response])
    }
}
