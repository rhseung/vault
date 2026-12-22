import CryptoKit
import Foundation
import ImageIO
import Testing
import VaultKit
import VaultUI

@testable import Items

@Test @MainActor func itemsViewBuilds() {
    _ = ItemsView().body
}

private struct Create: Encodable {
    let type: String
    let title: String
    let fields: [String: String]
}

@MainActor
func seededModel(copied: @escaping @MainActor (String, Bool) -> Void = { _, _ in }) throws -> ItemsModel {
    let engine = VaultEngine(device: "test")
    let seeds = [
        Create(
            type: "login",
            title: "GitHub",
            fields: [
                "username": "rhseung",
                "password": "fake-password-1",
                "website": "https://github.com",
                "otp": "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP",
            ]
        ),
        Create(
            type: "login",
            title: "AWS",
            fields: ["username": "root", "password": "fake-password-2", "website": "https://console.aws.amazon.com"]
        ),
        Create(type: "login", title: "카카오", fields: ["username": "test@example.com", "password": "fake-password-3"]),
        Create(type: "database", title: "Supabase", fields: ["host": "db.example.test", "user": "postgres", "password": "fake"]),
        Create(type: "wifi", title: "GIST-5G", fields: ["ssid": "GIST-5G", "password": "fake-wifi", "security": "wpa3-personal"]),
        Create(type: "secure-note", title: "메모", fields: ["notes": "가짜 메모"]),
    ]
    for seed in seeds {
        _ = try engine.run("item.create", input: seed)
    }
    let model = ItemsModel(engine: engine, copier: copied)
    model.reload()
    for title in ["GitHub", "카카오"] {
        model.selection = model.items.first { $0.title == title }?.id
        model.toggleFavorite()
    }
    for (title, color) in [("AWS", "orange"), ("카카오", "yellow"), ("Supabase", "blue")] {
        model.selection = model.items.first { $0.title == title }?.id
        model.paint(color)
    }
    model.selection = model.items.first?.id
    return model
}

@Test @MainActor func paintsItemIconsFromThePalette() throws {
    let model = try seededModel()
    #expect(model.items.first { $0.title == "AWS" }?.color == "orange")
    #expect(model.items.first { $0.title == "GitHub" }?.color == nil)
    model.selection = model.items.first { $0.title == "AWS" }?.id
    model.paint(nil)
    #expect(model.items.first { $0.title == "AWS" }?.color == nil)
}

@Test @MainActor func picksAnEmojiOrAnImageForTheIcon() throws {
    let model = try seededModel()
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    #expect(model.iconChoices()?.sites == ["github.com"])
    #expect(IconImage.emoji("a") == nil)
    let emoji = try #require(IconImage.emoji(" 🐙 "))
    model.setIcon(emoji)
    #expect(model.items.first { $0.title == "GitHub" }?.icon == "emoji:🐙")
    #expect(model.items.first { $0.title == "GitHub" }?.site == "github.com")

    let file = FileManager.default.temporaryDirectory.appendingPathComponent("vault-icon-\(UUID().uuidString).png")
    defer { try? FileManager.default.removeItem(at: file) }
    let context = try #require(
        CGContext(
            data: nil,
            width: 600,
            height: 400,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
    )
    context.setFillColor(CGColor(red: 0.1, green: 0.5, blue: 0.4, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 600, height: 400))
    let destination = try #require(CGImageDestinationCreateWithURL(file as CFURL, "public.png" as CFString, 1, nil))
    CGImageDestinationAddImage(destination, try #require(context.makeImage()), nil)
    #expect(CGImageDestinationFinalize(destination))
    let image = try #require(IconImage.encode(file))
    #expect(image.hasPrefix("image:"))
    model.setIcon(image)
    #expect(model.failure == nil)
    #expect(model.items.first { $0.title == "GitHub" }?.icon == image)
    model.setIcon(nil)
    #expect(model.items.first { $0.title == "GitHub" }?.icon == nil)
}

@Test @MainActor func listsAndFiltersItems() throws {
    let model = try seededModel()
    #expect(model.allCount == 6)
    #expect(model.items.first?.title == "AWS")
    #expect(model.items.first { $0.title == "GitHub" }?.subtitle == "rhseung")
    #expect(model.categoryCounts[.login] == 3)
    #expect(model.favoriteCount == 2)
    #expect(model.twoFactorCount == 1)
    #expect(model.atRiskCount == 3)
    model.filter = .favorites
    #expect(model.items.map(\.title) == ["GitHub", "카카오"])
    model.filter = .twoFactor
    #expect(model.items.map(\.title) == ["GitHub"])
    model.filter = .atRisk
    #expect(model.items.map(\.title) == ["AWS", "GitHub", "Supabase"])
    #expect(model.health.findings.map(\.issue.problem) == [.weak, .twoFactor, .passkey])
    #expect(model.health.count(.twoFactor) == 1)
    model.filter = .category(.wifi)
    #expect(model.items.map(\.title) == ["GIST-5G"])
    model.filter = .all
    model.query = "git"
    #expect(model.items.map(\.title) == ["GitHub"])
    #expect(model.selection == model.items.first?.id)
    #expect(model.detail?.website == "github.com")
}

@MainActor
final class Copies {
    var texts: [String] = []
    var concealed: [Bool] = []
}

@Test @MainActor func copiesConcealedValuesOnlyOnRequest() throws {
    let copies = Copies()
    let model = try seededModel { text, concealed in
        copies.texts.append(text)
        copies.concealed.append(concealed)
    }
    model.query = "GitHub"
    let password = try #require(model.detail?.fields.first { $0.id == "password" })
    #expect(password.value == nil)
    model.copy(password)
    #expect(copies.texts == ["fake-password-1"])
    #expect(copies.concealed == [true])
    model.toggleReveal(password)
    #expect(model.revealed["password"] == "fake-password-1")
    model.selection = nil
    #expect(model.revealed.isEmpty)
}

@Test @MainActor func showsAndCopiesTheCurrentOneTimeCode() throws {
    let copies = Copies()
    let model = try seededModel { text, concealed in
        copies.texts.append(text)
        copies.concealed.append(concealed)
    }
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    let code = try #require(model.oneTimeCode())
    #expect(code.code.count == 6)
    #expect(code.period == 30)
    #expect((1...30).contains(code.remainingSeconds))
    model.copyOneTimeCode()
    #expect(copies.concealed.last == true)
    #expect(copies.texts.last?.count == 6)
    #expect(OneTimeCodeFormat.grouped("482913") == "482 913")
    #expect(OneTimeCodeFormat.grouped("12345678") == "1234 5678")
}

@Test @MainActor func checksBreachesThroughHashPrefixesOnly() async throws {
    let asked = Asked()
    let engine = VaultEngine(device: "test")
    _ = try engine.run("item.create", input: Create(type: "login", title: "Old", fields: ["password": "same-long-password"]))
    let breaches = BreachRanges { request in
        let prefix = request.url?.lastPathComponent ?? ""
        guard request.url?.host == "api.pwnedpasswords.com" else { return Data("[]".utf8) }
        await asked.add(prefix)
        // SHA-1("same-long-password")의 뒷부분.
        return Data("\(Asked.suffix(of: "same-long-password", prefix: prefix)):9\r\n".utf8)
    }
    let model = ItemsModel(engine: engine, breaches: breaches)
    model.reload()
    #expect(model.health.count(.breached) == 0)
    await model.checkBreaches()
    #expect(model.health.count(.breached) == 1)
    let prefixes = await asked.prefixes
    #expect(prefixes.count == 1 && prefixes.allSatisfy { $0.count == 5 })
}

actor Asked {
    var prefixes: [String] = []

    func add(_ prefix: String) { prefixes.append(prefix) }

    static func suffix(of password: String, prefix: String) -> String {
        let hash = Insecure.SHA1.hash(data: Data(password.utf8)).map { String(format: "%02X", $0) }.joined()
        return hash.hasPrefix(prefix) ? String(hash.dropFirst(5)) : "0000000000000000000000000000000000A"
    }
}

@Test @MainActor func editsTitleAndFields() throws {
    let model = try seededModel()
    model.query = "AWS"
    model.beginEditing()
    model.draft?.title = "AWS 콘솔"
    if let index = model.draft?.fields.firstIndex(where: { $0.id == "username" }) {
        model.draft?.fields[index].value = "admin"
    }
    model.addField()
    if let last = model.draft?.fields.indices.last {
        model.draft?.fields[last].label = "계정 번호"
        model.draft?.fields[last].value = "123456789012"
    }
    model.saveEditing()
    #expect(!model.isEditing)
    model.query = "AWS"
    #expect(model.detail?.title == "AWS 콘솔")
    #expect(model.detail?.fields.first { $0.id == "username" }?.value == "admin")
    #expect(model.detail?.fields.contains { $0.label == "계정 번호" && $0.value == "123456789012" } == true)
}

@Test @MainActor func addsASecondWebsite() throws {
    let model = try seededModel()
    model.query = "AWS"
    model.beginEditing()
    model.addField(.website)
    if let last = model.draft?.fields.indices.last {
        model.draft?.fields[last].value = "https://signin.aws.amazon.com"
    }
    model.saveEditing()
    let websites = model.detail?.fields.filter { $0.kind == "url" }.map(\.value)
    #expect(websites?.last == "https://signin.aws.amazon.com")
    #expect(model.detail?.fields.last?.label == "웹사이트")
}

@Test @MainActor func setsHowAWebsiteMatchesPages() throws {
    let model = try seededModel()
    model.query = "AWS"
    model.beginEditing()
    let index = try #require(model.draft?.fields.firstIndex { $0.kind == "url" })
    model.draft?.fields[index].urlMatch = .host
    model.addField(.website)
    if let last = model.draft?.fields.indices.last {
        model.draft?.fields[last].value = "https://signin.aws.amazon.com/oauth"
        model.draft?.fields[last].urlMatch = .exact
    }
    model.saveEditing()
    #expect(model.failure == nil)
    let modes = model.detail?.fields.filter { $0.kind == "url" }.map(\.urlMatch)
    #expect(modes == ["host", "exact"])
    model.beginEditing()
    #expect(model.draft?.fields.filter { $0.kind == "url" }.map(\.urlMatch) == [.host, .exact])
}

@Test @MainActor func asksAgainBeforeShowingAFieldMarkedForReauth() async throws {
    let model = try seededModel()
    var asked: [String] = []
    var answer = false
    model.confirm = { reason in
        asked.append(reason)
        return answer
    }
    model.query = "AWS"
    model.beginEditing()
    let index = try #require(model.draft?.fields.firstIndex { $0.id == "password" })
    model.draft?.fields[index].reauth = true
    model.saveEditing()
    let password = try #require(model.detail?.fields.first { $0.id == "password" })
    #expect(password.reauth == true)

    model.toggleReveal(password)
    for _ in 0..<10 { await Task.yield() }
    #expect(model.revealed["password"] == nil)
    answer = true
    model.toggleReveal(password)
    for _ in 0..<10 { await Task.yield() }
    #expect(model.revealed["password"] == "fake-password-2")
    #expect(asked.count == 2)

    let username = try #require(model.detail?.fields.first { $0.id == "username" })
    model.copy(username)
    #expect(asked.count == 2)
}

@Test func opensWebsitesSavedWithoutAScheme() {
    #expect(WebsiteRow.openable("github.com")?.absoluteString == "https://github.com")
    #expect(WebsiteRow.openable("https://github.com/login")?.absoluteString == "https://github.com/login")
    #expect(WebsiteRow.openable("app://com.example.app") == nil)
    #expect(WebsiteRow.openable("메모") == nil)
}

@Test @MainActor func editsSectionsTagsOrderAndStructuredFields() throws {
    let model = try seededModel()
    model.query = "AWS"
    model.beginEditing()
    model.draft?.tags = "업무, 클라우드"
    model.addSection()
    let section = try #require(model.draft?.sections.last?.id)
    model.draft?.sections[0].label = "IAM"
    model.addField(.name, section: section)
    let name = try #require(model.draft?.fields.last?.id)
    if let last = model.draft?.fields.indices.last {
        model.draft?.fields[last].label = "담당자"
        model.draft?.fields[last].value = JSONFields.encode(["family": "류", "given": "현승"])
    }
    model.addField(.multiline)
    if let last = model.draft?.fields.indices.last {
        model.draft?.fields[last].label = "메모"
        model.draft?.fields[last].value = "첫 줄\n둘째 줄"
    }
    model.moveField("password", by: -1)
    model.moveField(name, by: -1)
    model.saveEditing()
    #expect(model.failure == nil)
    model.query = "AWS"
    let detail = try #require(model.detail)
    #expect(detail.tags == ["업무", "클라우드"])
    #expect(detail.sections.map(\.label) == ["IAM"])
    let owner = try #require(detail.fields.first { $0.label == "담당자" })
    #expect(owner.section == detail.sections.first?.id)
    #expect(owner.text.contains("류현승"))
    #expect(detail.fields.first { $0.label == "메모" }?.value == "첫 줄\n둘째 줄")
    let order = detail.fields.map(\.id)
    #expect((order.firstIndex(of: "password") ?? 0) < (order.firstIndex(of: "username") ?? 0))

    model.beginEditing()
    model.removeSection(try #require(model.detail?.sections.first?.id))
    model.saveEditing()
    #expect(model.detail?.sections.isEmpty == true)
    #expect(model.detail?.fields.contains { $0.label == "담당자" } == false)
}

@Test func generatesPasswordsOfTheChosenLengthAndStyle() throws {
    var options = PasswordGeneratorOptions()
    options.length = 32
    let strong = try #require(options.generate())
    #expect(strong.count == 32)
    #expect(strong.contains { !$0.isLetter && !$0.isNumber })
    options.symbols = false
    options.digits = false
    options.length = 12
    let plain = try #require(options.generate())
    #expect(plain.count == 12)
    #expect(plain.allSatisfy { $0.isLetter })
    options.style = .words
    options.count = 5
    #expect(options.generate()?.split(separator: "-").count == 5)
    options.style = .pin
    #expect(options.unit == "6자리")
    #expect(options.generate()?.allSatisfy { $0.isNumber } == true)
}

@Test func remembersGeneratorOptions() throws {
    let defaults = try #require(UserDefaults(suiteName: "generator-test"))
    var options = PasswordGeneratorOptions()
    options.style = .words
    options.symbols = false
    options.store(defaults)
    #expect(PasswordGeneratorOptions.stored(defaults) == options)
    defaults.removePersistentDomain(forName: "generator-test")
}

@Test @MainActor func forgetsGeneratedPasswordsOnLock() throws {
    let model = try seededModel()
    GeneratedHistory.add("가짜-값-하나")
    #expect(GeneratedHistory.values == ["가짜-값-하나"])
    model.lockDown()
    #expect(GeneratedHistory.values.isEmpty)
}

@Test @MainActor func trashesAndRestores() throws {
    let model = try seededModel()
    model.query = "카카오"
    model.trash()
    #expect(model.trashCount == 1)
    model.query = ""
    model.filter = .trash
    #expect(model.items.map(\.title) == ["카카오"])
    model.restore()
    #expect(model.trashCount == 0)
}

@MainActor
@Test func showsEarlierPasswordsAndPutsOneBack() throws {
    let model = try seededModel()
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    let field = try #require(model.historyField)
    #expect(field.id == "password")
    #expect(model.fieldHistory("password").isEmpty)
    model.beginEditing()
    let index = try #require(model.draft?.fields.firstIndex { $0.id == "password" })
    model.draft?.fields[index].value = "fake-password-2"
    model.saveEditing()
    let history = model.fieldHistory("password")
    #expect(history.map(\.value) == ["fake-password-1"])
    model.restore(try #require(history.first), field: "password")
    #expect(model.fieldHistory("password").map(\.value) == ["fake-password-2"])
}
