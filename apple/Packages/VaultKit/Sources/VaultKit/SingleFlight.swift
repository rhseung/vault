// 하는 중에 또 부르면 새로 시작하지 않고 하던 일의 결과를 함께 기다린다.
@MainActor
final class SingleFlight {
    private var running: Task<Void, any Error>?

    func run(_ work: @escaping @MainActor () async throws -> Void) async throws {
        if let running { return try await running.value }
        let task = Task { @MainActor in
            defer { running = nil }
            try await work()
        }
        running = task
        try await task.value
    }
}
