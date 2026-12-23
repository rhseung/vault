import Foundation

struct FieldDraft: Identifiable, Equatable {
    var id: String
    var label: String
    var value: String
    var original: String
    var section: String?
    var concealed: Bool
    var kind = "text"
    var originalKind = "text"
    var custom = true
    var isNew = false
    // 타입 템플릿에 있지만 항목에는 아직 없는 칸. 값을 적은 것만 저장한다.
    var templateLabel: String?
    var urlMatch = URLMatch.domain
    var originalURLMatch = URLMatch.domain
    var autosubmit = AutoSubmit.usual
    var originalAutosubmit = AutoSubmit.usual
    var reauth = false
    var originalReauth = false

    // 복구 코드와 env 묶음은 값을 통째로 고치지 않고 붙여넣은 글을 더한다. 패스키와 파일은 편집 화면에서 고치지 않는다.
    var editor: FieldEditor {
        switch kind {
        case "name": .name
        case "address": .address
        case "recovery-codes", "key-value": .paste
        case "passkey", "file": .readOnly
        case "multiline", "concealed-multiline": .multiline
        case "url": .website
        case "boolean": .toggle
        case "choice" where id == "security": .wifiSecurity
        default: concealed ? .concealed : .line
        }
    }

    var isTemplate: Bool { templateLabel != nil }

    var isKept: Bool { !isNew || !value.isEmpty || (!isTemplate && !label.isEmpty) }
}

enum WiFiSecurity: String, CaseIterable, Identifiable {
    case wpa3 = "wpa3-personal"
    case wpa2 = "wpa2-personal"
    case wpa = "wpa-personal"
    case wep
    case unsecured

    var id: String { rawValue }

    var title: String {
        switch self {
        case .wpa3: "WPA3"
        case .wpa2: "WPA2"
        case .wpa: "WPA"
        case .wep: "WEP"
        case .unsecured: "열림"
        }
    }
}

enum URLMatch: String, CaseIterable, Identifiable {
    case domain
    case host
    case exact
    case regex
    case never

    var id: String { rawValue }

    var title: String {
        switch self {
        case .domain: "같은 도메인"
        case .host: "같은 호스트"
        case .exact: "주소 전체"
        case .regex: "정규식"
        case .never: "제안 안 함"
        }
    }
}

enum AutoSubmit: String, CaseIterable, Identifiable {
    case usual = ""
    case always
    case never

    init(_ value: Bool?) {
        switch value {
        case .some(true): self = .always
        case .some(false): self = .never
        case .none: self = .usual
        }
    }

    var id: String { rawValue }

    var title: String {
        switch self {
        case .usual: "설정 따르기"
        case .always: "항상 제출"
        case .never: "제출 안 함"
        }
    }
}

enum FieldEditor {
    case line, concealed, multiline, website, name, address, paste, readOnly, toggle, wifiSecurity
}

enum NewFieldKind: String, CaseIterable, Identifiable {
    case text
    case concealed
    case multiline
    case website = "url"
    case email
    case phone
    case date
    case monthYear = "month-year"
    case number
    case pin
    case totp
    case name
    case address

    var id: String { rawValue }

    var title: String {
        switch self {
        case .text: "텍스트"
        case .concealed: "숨긴 값"
        case .multiline: "여러 줄"
        case .website: "웹사이트"
        case .email: "이메일"
        case .phone: "전화번호"
        case .date: "날짜"
        case .monthYear: "월과 연도"
        case .number: "숫자"
        case .pin: "PIN"
        case .totp: "일회용 코드"
        case .name: "이름"
        case .address: "주소"
        }
    }

    var concealed: Bool { self == .concealed || self == .pin }
}

struct SectionDraft: Identifiable, Equatable {
    var id: String
    var label: String
    var original: String
    var isNew = false
    var isTemplate = false
}

struct ItemDraft: Equatable {
    var title: String
    var tags: String
    var originalTags: [String]
    var sections: [SectionDraft]
    var fields: [FieldDraft]
    var removed: [String] = []
    var removedSections: [String] = []
    var originalLayout: [String] = []
    var isNew = false

    // 섹션 순서와 섹션마다의 칸 순서. 바뀌었을 때만 저장에서 다시 늘어놓는다.
    var layout: [String] {
        sections.map { "s:" + $0.id } + fields.map { "f:\($0.section ?? "")/\($0.id)" }
    }

    // 템플릿 섹션은 저장할 칸이 하나라도 있을 때만 항목에 생긴다.
    func keeps(_ section: SectionDraft) -> Bool {
        !section.isTemplate || fields(in: section.id).contains(where: \.isKept)
    }

    func fields(in section: String?) -> [FieldDraft] {
        fields.filter { $0.section == section }
    }

    var tagList: [String] {
        tags.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }
}
