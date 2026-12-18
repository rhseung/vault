#if canImport(LocalAuthentication) && !os(watchOS)
import LocalAuthentication

public enum Authenticator {
    // 생체 인증이 안 되면 기기 암호로 넘어간다. 취소와 실패는 모두 false다.
    public static func confirm(_ reason: String) async -> Bool {
        let context = LAContext()
        do {
            return try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
        } catch {
            return false
        }
    }

    #if os(macOS)
    public static func confirmWithWatch(_ reason: String) async -> Bool {
        let context = LAContext()
        do {
            return try await context.evaluatePolicy(.deviceOwnerAuthenticationWithWatch, localizedReason: reason)
        } catch {
            return false
        }
    }
    #endif
}
#endif
