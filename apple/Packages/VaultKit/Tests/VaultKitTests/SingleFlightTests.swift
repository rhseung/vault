import Testing

@testable import VaultKit

@MainActor
struct SingleFlightTests {
    private struct Failed: Error {}

    private final class Counter {
        var value = 0
    }

    @Test func callsDuringTheWorkShareOneRun() async throws {
        let flight = SingleFlight()
        let (gate, open) = AsyncStream.makeStream(of: Void.self)
        let runs = Counter()
        let work: @MainActor () async throws -> Void = {
            runs.value += 1
            for await _ in gate { break }
        }
        let first = Task { try await flight.run(work) }
        while runs.value == 0 { await Task.yield() }
        let second = Task { try await flight.run(work) }
        for _ in 0..<10 { await Task.yield() }
        open.yield()
        open.finish()
        try await first.value
        try await second.value
        #expect(runs.value == 1)
    }

    @Test func failureDoesNotBlockTheNextRun() async throws {
        let flight = SingleFlight()
        await #expect(throws: Failed.self) { try await flight.run { throw Failed() } }
        let runs = Counter()
        try await flight.run { runs.value += 1 }
        #expect(runs.value == 1)
    }
}
