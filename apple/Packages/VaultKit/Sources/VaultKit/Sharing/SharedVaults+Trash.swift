#if !os(watchOS)
import Foundation

extension SharedVaults {
    // 다시 잠금을 풀 때는 discover 대신 휴지통만 비운다. discover는 받은 키 봉투로 키 묶음을 다시 저장한다.
    // 처음 열 때 오프라인이었거나 도중에 잠겨 discover가 끝나지 못했으면 다시 한다.
    public func resume() async {
        if failure == nil { await sweepTrash() } else { await discover() }
    }

    func sweepTrash() async {
        for (vault, sync) in syncs {
            guard let engine = engines[vault] else { continue }
            await TrashSweeper.sweep(engine, after: sync)
        }
    }
}
#endif
