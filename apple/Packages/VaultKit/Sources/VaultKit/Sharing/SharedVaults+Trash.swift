#if !os(watchOS)
import Foundation

extension SharedVaults {
    // 다시 잠금을 풀 때는 discover 대신 이것만 부른다. discover는 받은 키 봉투로 키 묶음을 다시 저장한다.
    public func sweepTrash() async {
        for (vault, sync) in syncs {
            guard let engine = engines[vault] else { continue }
            await TrashSweeper.sweep(engine, after: sync)
        }
    }
}
#endif
