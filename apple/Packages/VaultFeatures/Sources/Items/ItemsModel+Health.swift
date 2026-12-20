import Foundation
import VaultKit

extension ItemsModel {
    func summary(_ id: String) -> ItemSummary? {
        summaries[id]
    }

    // 유출 여부는 비밀번호 해시 앞 다섯 글자만 밖에 묻는다. 결과는 잠글 때까지 들고 있다.
    public func checkBreaches() async {
        guard let breaches, !checkingBreaches else { return }
        checkingBreaches = true
        defer { checkingBreaches = false }
        breachRanges = await breaches.ranges(for: health.breachPrefixes)
        reload()
    }

    func open(_ id: String, editing: Bool) {
        filter = .all
        selection = id
        if editing { beginEditing() }
    }

    func checkHealth() throws -> HealthReport {
        let result = try engine.run("item.health", input: HealthInput(ranges: breachRanges))
        return try decoder.decode(HealthReport.self, from: result.output)
    }
}

struct HealthInput: Encodable {
    let ranges: [String: String]
}
