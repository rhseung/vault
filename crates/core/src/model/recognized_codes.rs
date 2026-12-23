use std::fmt;

use super::RecoveryCodes;

/// A line of recognized text. The origin is the top left corner and both axes run from 0 to 1.
#[derive(Clone)]
pub struct RecognizedLine {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Default)]
pub struct RecognizedCodes {
    pub codes: Vec<String>,
    /// A title such as "Recovery codes" stands right above the codes.
    pub titled: bool,
    /// No title was found, and one would change the answer.
    pub wants_title: bool,
}

// 화면 글자와 코드가 로그에 남지 않게 값은 찍지 않는다.
impl fmt::Debug for RecognizedLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecognizedLine")
            .field("x", &self.x)
            .field("y", &self.y)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for RecognizedCodes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecognizedCodes")
            .field("count", &self.codes.len())
            .field("titled", &self.titled)
            .field("wants_title", &self.wants_title)
            .finish()
    }
}

const LIST_MIN: usize = 4;
const CODE_MIN: usize = 6;
const LONE_MIN: usize = 10;
const TITLE_REACH: f64 = 12.0;
const ROW_REACH: f64 = 4.0;
const SIDE_REACH: f64 = 0.1;

const TITLES: [&str; 10] = [
    "recoverycode",
    "recoverykey",
    "backupcode",
    "emergencycode",
    "scratchcode",
    "복구코드",
    "복구키",
    "백업코드",
    "예비코드",
    "비상코드",
];

struct Token<'a> {
    code: String,
    line: &'a RecognizedLine,
}

impl Token<'_> {
    fn len(&self) -> usize {
        self.code.chars().filter(char::is_ascii_alphanumeric).count()
    }

    fn has_digit(&self) -> bool {
        self.code.contains(|c: char| c.is_ascii_digit())
    }

    fn has_letter(&self) -> bool {
        self.code.contains(|c: char| c.is_ascii_alphabetic())
    }

    fn layout(&self) -> Vec<usize> {
        self.code.split(['-', ' ']).map(str::len).collect()
    }

    fn looks_like_code(&self) -> bool {
        let layout = self.layout();
        // 띄어 쓴 코드는 같은 길이로 끊는다. "iPhone 17 Pro" 같은 말을 여기서 거른다.
        if self.code.contains(' ') && layout.iter().any(|n| *n != layout[0]) {
            return false;
        }
        self.len() >= CODE_MIN && !self.is_date_or_phone(&layout)
    }

    fn is_date_or_phone(&self, layout: &[usize]) -> bool {
        !self.has_letter()
            && match layout {
                [4, 2, 2] | [2, 2, 4] => true,
                [2 | 3, 3 | 4, 4] => self.code.starts_with('0'),
                _ => false,
            }
    }
}

struct Area {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    row: f64,
}

impl Area {
    fn of(tokens: &[&Token]) -> Self {
        let mut area = Self {
            left: f64::INFINITY,
            right: 0.0,
            top: f64::INFINITY,
            bottom: 0.0,
            row: 0.0,
        };
        for line in tokens.iter().map(|t| t.line) {
            area.left = area.left.min(line.x);
            area.right = area.right.max(line.x + line.width);
            area.top = area.top.min(line.y);
            area.bottom = area.bottom.max(line.y + line.height);
            area.row = area.row.max(line.height);
        }
        area
    }

    fn contains(&self, line: &RecognizedLine) -> bool {
        let x = line.x + line.width / 2.0;
        let y = line.y + line.height / 2.0;
        (self.left..=self.right).contains(&x) && (self.top - self.row..=self.bottom + self.row).contains(&y)
    }

    fn is_titled_by(&self, title: &RecognizedLine) -> bool {
        let row = self.row.max(title.height);
        title.y <= self.top + row
            && self.top - (title.y + title.height) <= TITLE_REACH * row
            && title.x <= self.right + SIDE_REACH
            && title.x + title.width >= self.left - SIDE_REACH
    }
}

/// Text recognition reads some Latin letters as Cyrillic ones that look the same, which breaks codes and keys.
#[must_use]
pub fn fold_lookalikes(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{0430}' => 'a',
            '\u{0441}' => 'c',
            '\u{0435}' => 'e',
            '\u{0456}' => 'i',
            '\u{0458}' => 'j',
            '\u{043E}' => 'o',
            '\u{0440}' => 'p',
            '\u{0455}' => 's',
            '\u{0445}' => 'x',
            '\u{0443}' => 'y',
            '\u{0410}' => 'A',
            '\u{0412}' => 'B',
            '\u{0421}' => 'C',
            '\u{0415}' => 'E',
            '\u{041D}' => 'H',
            '\u{0406}' => 'I',
            '\u{0408}' => 'J',
            '\u{041A}' => 'K',
            '\u{041C}' => 'M',
            '\u{041E}' => 'O',
            '\u{0420}' => 'P',
            '\u{0405}' => 'S',
            '\u{0422}' => 'T',
            '\u{0425}' => 'X',
            '\u{0423}' => 'Y',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            other => other,
        })
        .collect()
}

/// Finds recovery codes among all the text on a screen, where most words are not codes.
///
/// Codes come as a list of same-length strings close together. A lone code counts only under a title.
/// `titles` are the lines searched for a title; they may come from a second pass in another language.
#[must_use]
pub fn find_recovery_codes(lines: &[RecognizedLine], titles: &[RecognizedLine]) -> RecognizedCodes {
    let titles: Vec<&RecognizedLine> = titles.iter().filter(|l| is_title(&l.text)).collect();
    let tokens: Vec<Token> = lines
        .iter()
        .flat_map(|line| {
            RecoveryCodes::parse(&line.text)
                .into_iter()
                .flat_map(mend_spaces)
                .map(move |code| Token { code, line })
        })
        .filter(Token::looks_like_code)
        .collect();

    let mut unsure: Vec<&Token> = Vec::new();
    let mut has_candidate = false;
    let mut sure: Vec<&Token> = Vec::new();
    for run in runs(&tokens) {
        let area = Area::of(&run);
        let has_title = titles.iter().any(|t| area.is_titled_by(t));
        let is_list = run.len() >= LIST_MIN;
        let is_lone_code = run
            .iter()
            .all(|t| t.len() >= LONE_MIN && t.has_digit() && t.has_letter());
        if !is_list && !is_lone_code {
            continue;
        }
        has_candidate = true;
        if has_title {
            sure.extend(with_letter_only(run, &area, &tokens));
        } else if is_list && run.len() > unsure.len() {
            unsure = with_letter_only(run, &area, &tokens);
        }
    }
    let is_titled = !sure.is_empty();
    let mut found = if is_titled { sure } else { unsure };
    found.sort_by(|a, b| a.line.y.total_cmp(&b.line.y).then(a.line.x.total_cmp(&b.line.x)));
    let mut codes: Vec<String> = Vec::new();
    for token in found {
        if !codes.contains(&token.code) {
            codes.push(token.code.clone());
        }
    }
    RecognizedCodes {
        codes,
        titled: is_titled,
        wants_title: has_candidate && !is_titled,
    }
}

// 글자 인식은 두 열을 한 칸만 띄어 한 줄로 잇거나, 하이픈이 든 코드 안에 없는 칸을 넣는다.
fn mend_spaces(code: String) -> Vec<String> {
    if !code.contains('-') || !code.contains(' ') {
        return vec![code];
    }
    let parts: Vec<&str> = code.split(' ').collect();
    if parts.iter().all(|p| p.trim_matches('-').contains('-')) {
        parts.into_iter().map(str::to_owned).collect()
    } else {
        vec![parts.concat()]
    }
}

fn is_title(text: &str) -> bool {
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    TITLES.iter().any(|t| compact.contains(t))
}

// 숫자가 든 코드를 길이가 같은 것끼리, 세로로 이어진 것끼리 묶는다.
fn runs<'a>(tokens: &'a [Token<'a>]) -> Vec<Vec<&'a Token<'a>>> {
    let mut sorted: Vec<&Token> = tokens.iter().filter(|t| t.has_digit()).collect();
    sorted.sort_by(|a, b| a.len().cmp(&b.len()).then(a.line.y.total_cmp(&b.line.y)));
    let mut out: Vec<Vec<&Token>> = Vec::new();
    for token in sorted {
        let joins = out.last().and_then(|run| run.last()).is_some_and(|last| {
            let row = last.line.height.max(token.line.height);
            last.len() == token.len() && token.line.y - last.line.y <= ROW_REACH * row
        });
        match out.last_mut() {
            Some(run) if joins => run.push(token),
            _ => out.push(vec![token]),
        }
    }
    out
}

// 무작위 코드에는 숫자가 하나도 없는 것도 섞인다. 목록 안에 같은 모양으로 있을 때만 코드로 본다.
fn with_letter_only<'a>(run: Vec<&'a Token<'a>>, area: &Area, tokens: &'a [Token<'a>]) -> Vec<&'a Token<'a>> {
    if !run.iter().any(|t| t.has_letter()) {
        return run;
    }
    let layout = run[0].layout();
    let extra = tokens
        .iter()
        .filter(|t| !t.has_digit() && t.layout() == layout && area.contains(t.line));
    run.iter().copied().chain(extra).collect()
}

#[cfg(test)]
mod tests {
    use super::{RecognizedLine, find_recovery_codes, fold_lookalikes};

    const ROW: f64 = 0.02;

    fn at(text: &str, x: f64, row: f64) -> RecognizedLine {
        RecognizedLine {
            text: text.into(),
            x,
            y: row * ROW,
            width: 0.15,
            height: ROW * 0.7,
        }
    }

    fn column(texts: &[&str], x: f64, first: f64) -> Vec<RecognizedLine> {
        (0u32..)
            .zip(texts)
            .map(|(n, text)| at(text, x, first + f64::from(n)))
            .collect()
    }

    fn found(lines: &[RecognizedLine]) -> (Vec<String>, bool) {
        let out = find_recovery_codes(lines, lines);
        (out.codes, out.titled)
    }

    #[test]
    fn ordinary_screen_text_has_no_codes() {
        let mut lines = column(
            &[
                "File",
                "Edit",
                "View",
                "Bookmarks",
                "Settings",
                "Security",
                "Documents",
                "Downloads",
                "Scan this QR code",
                "iPhone 17 Pro",
                "Cancel",
                "Continue",
            ],
            0.1,
            1.0,
        );
        lines.extend(column(
            &[
                "2026-12-20",
                "2026-12-21",
                "2026-12-22",
                "2026-12-23",
                "2026-12-24",
            ],
            0.5,
            1.0,
        ));
        lines.extend(column(
            &["010-0000-0001", "010-0000-0002", "010-0000-0003", "010-0000-0004"],
            0.7,
            1.0,
        ));
        lines.extend(column(
            &["2023", "2024", "2025", "2026", "1080", "1440"],
            0.9,
            1.0,
        ));
        assert_eq!(found(&lines), (vec![], false));
        lines.push(at("Save your recovery codes", 0.1, 14.0));
        assert_eq!(found(&lines), (vec![], false));
    }

    #[test]
    fn scattered_lookalikes_are_not_a_list() {
        let lines: Vec<_> = (0u32..6)
            .map(|n| at(&format!("a1b2c{n}"), 0.1, f64::from(n) * 8.0))
            .collect();
        assert_eq!(found(&lines), (vec![], false));
    }

    #[test]
    fn a_titled_list_keeps_letter_only_codes_and_skips_words() {
        let mut lines = vec![
            at("Two-factor recovery codes", 0.3, 1.0),
            at("Keep these somewhere safe", 0.3, 2.0),
            at("Download", 0.3, 9.5),
            at("Settings", 0.01, 5.0),
        ];
        lines.extend(column(
            &["1a2b3c4d", "5e6f7g8h", "qwertyui", "9i0j1k2l"],
            0.3,
            4.0,
        ));
        lines.extend(column(&["3m4n5o6p", "7q8r9s0t"], 0.5, 4.0));
        let (codes, titled) = found(&lines);
        assert!(titled);
        assert_eq!(
            codes,
            [
                "1a2b3c4d", "3m4n5o6p", "5e6f7g8h", "7q8r9s0t", "qwertyui", "9i0j1k2l"
            ]
        );
    }

    #[test]
    fn a_list_without_a_title_is_found_but_not_sure() {
        let lines = column(
            &["1. 1234 5678", "2. 2345 6789", "3. 3456 7890", "4. 4567 8901"],
            0.3,
            4.0,
        );
        let (codes, titled) = found(&lines);
        assert_eq!(codes, ["1234 5678", "2345 6789", "3456 7890", "4567 8901"]);
        assert!(!titled);
        let korean = [at("백업 코드", 0.3, 1.0)];
        assert!(find_recovery_codes(&lines, &korean).titled);
        let elsewhere = [at("백업 코드", 0.3, 40.0)];
        assert!(!find_recovery_codes(&lines, &elsewhere).titled);
    }

    #[test]
    fn spaces_added_by_recognition_are_mended() {
        let lines = column(
            &["1a2b3-c4d5e 6f7g8-h9j2k", "3m4n5- p6q7r", "8s9t2-u3v4 w"],
            0.3,
            4.0,
        );
        assert_eq!(
            found(&lines).0,
            ["1a2b3-c4d5e", "6f7g8-h9j2k", "3m4n5-p6q7r", "8s9t2-u3v4w"]
        );
    }

    #[test]
    fn lookalike_letters_become_latin() {
        assert_eq!(fold_lookalikes("5\u{0445}6y7\u{2013}z8a9b"), "5x6y7-z8a9b");
        assert_eq!(fold_lookalikes("복구 코드"), "복구 코드");
    }

    #[test]
    fn a_lone_code_needs_a_title() {
        let code = at("ABCD1-EFGH2-JKLM3-NPQR4-STUV5", 0.3, 4.0);
        let alone = find_recovery_codes(std::slice::from_ref(&code), &[]);
        assert!(alone.codes.is_empty() && alone.wants_title);
        let lines = [at("Your recovery code", 0.3, 2.0), code];
        assert_eq!(
            found(&lines),
            (vec!["ABCD1-EFGH2-JKLM3-NPQR4-STUV5".into()], true)
        );
    }
}
