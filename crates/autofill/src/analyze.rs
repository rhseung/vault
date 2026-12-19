use vault_core::autofill::rule::SiteRule;

use crate::classify::{FieldHints, Guess, Source, score};
use crate::heuristics::{self, Plan, Step};
use crate::keypad::virtual_keypad;
use crate::rules::{self, Learned};
use crate::sites::{self, SiteFile};
use crate::split::{self, Group};

#[derive(Debug, Clone)]
pub struct Analysis<'r> {
    pub guesses: Vec<Option<Guess>>,
    pub learned: Vec<Option<Learned<'r>>>,
    pub keypad: Vec<bool>,
    pub groups: Vec<Group>,
    pub trace: Vec<Step>,
}

impl Analysis<'_> {
    #[must_use]
    pub fn explain(&self, field: usize) -> Vec<Step> {
        self.trace.iter().filter(|s| s.field == field).copied().collect()
    }
}

// 우선순위: 내 사이트 규칙 > 번들 사이트 파일 > autocomplete > 휴리스틱 > 키워드 점수.
// 앞의 둘은 칸을 잠가 휴리스틱이 덮지 못하게 한다.
// page는 주소 전체(https://host/path) 또는 호스트만 받는다. 사이트 파일의 paths는 주소를 줄 때만 가린다.
#[must_use]
pub fn analyze<'r>(page: Option<&str>, fields: &[FieldHints<'_>], rules: &'r [SiteRule]) -> Analysis<'r> {
    analyze_with(page, fields, rules, sites::bundled())
}

fn split(page: &str) -> (String, String) {
    if page.contains("://")
        && let Ok(url) = url::Url::parse(page)
    {
        return (
            url.host_str().unwrap_or_default().to_owned(),
            url.path().to_owned(),
        );
    }
    (page.to_owned(), "/".to_owned())
}

#[must_use]
pub fn analyze_with<'r>(
    page: Option<&str>,
    fields: &[FieldHints<'_>],
    rules: &'r [SiteRule],
    site_files: &[SiteFile],
) -> Analysis<'r> {
    let initial = fields.iter().map(|f| score(f).first().copied()).collect();
    let mut plan = Plan::new(fields, initial);
    let mut keypad: Vec<bool> = fields.iter().map(virtual_keypad).collect();
    let page = page.map(split);
    let learned = page.as_ref().map_or_else(
        || vec![None; fields.len()],
        |(h, _)| rules::lookup(h, fields, rules),
    );
    if let Some((host, path)) = &page {
        sites::apply(site_files, host, path, &mut plan, &mut keypad);
    }
    for (i, learned) in learned.iter().enumerate() {
        match learned {
            Some(Learned::Never) => plan.lock(i, Source::Rule, None),
            Some(Learned::Kind(kind)) => plan.lock(i, Source::Rule, Some(kind)),
            Some(Learned::Field(_)) | None => {}
        }
    }
    heuristics::run(&mut plan);
    let (guesses, trace) = plan.finish();
    let groups = split::groups(fields, &guesses);
    Analysis {
        guesses,
        learned,
        keypad,
        groups,
        trace,
    }
}

#[cfg(test)]
mod tests {
    use super::analyze_with;
    use crate::classify::{FieldHints, Source};
    use crate::sites::SiteFile;

    #[test]
    fn a_site_file_pins_a_box_and_heuristics_leave_it_alone() {
        let files = SiteFile::parse(
            r#"
hosts = ["bank.example"]

[[fields]]
name = "loginId"
kind = "username"

[[fields]]
id = "pwd"
keypad = true
never = true
"#,
        );
        assert!(files.is_ok());
        let files: Vec<SiteFile> = files.into_iter().collect();
        let fields = [
            FieldHints {
                name: Some("loginId"),
                input_type: Some("email"),
                ..FieldHints::default()
            },
            FieldHints {
                id: Some("pwd"),
                input_type: Some("password"),
                ..FieldHints::default()
            },
        ];
        let analysis = analyze_with(Some("https://www.bank.example/login"), &fields, &[], &files);
        assert_eq!(
            analysis.guesses[0].map(|g| (g.kind, g.source)),
            Some(("username", Source::Site))
        );
        assert_eq!(analysis.guesses[1], None);
        assert_eq!(analysis.keypad, [false, true]);
        let elsewhere = analyze_with(Some("other.example"), &fields, &[], &files);
        assert_eq!(elsewhere.guesses[0].map(|g| g.kind), Some("email"));
        assert_eq!(elsewhere.guesses[1].map(|g| g.kind), Some("current-password"));
    }

    #[test]
    fn explain_lists_every_step_for_a_box() {
        let fields = [
            FieldHints {
                input_type: Some("password"),
                label: Some("비밀번호"),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                label: Some("비밀번호 확인"),
                ..FieldHints::default()
            },
        ];
        let analysis = analyze_with(None, &fields, &[], &[]);
        let steps = analysis.explain(0);
        assert_eq!(steps.first().map(|s| s.source), Some(Source::Keyword));
        assert_eq!(
            steps.last().map(|s| (s.source, s.after)),
            Some((Source::Heuristic("passwords"), Some("new-password")))
        );
    }
}
