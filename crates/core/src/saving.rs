#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    Login,
    Signup,
    Change,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Submission<'a> {
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
    pub new_password: Option<&'a str>,
    pub confirm: Option<&'a str>,
}

// 이 사이트에 맞는 저장된 로그인. 값 비교는 맥 앱 안에서만 하고 결과만 내보낸다.
#[derive(Debug, Clone, Copy)]
pub struct Saved<'a> {
    pub item: &'a str,
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
    pub draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOffer {
    Nothing,
    SaveNew,
    UpdatePassword { item: String },
    FinishDraft { item: String },
}

fn same_user(a: Option<&str>, b: Option<&str>) -> bool {
    match (a.map(str::trim), b.map(str::trim)) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

fn present(value: Option<&str>) -> Option<&str> {
    value.filter(|v| !v.is_empty())
}

#[must_use]
pub fn decide(kind: FormKind, submission: &Submission<'_>, saved: &[Saved<'_>]) -> SaveOffer {
    let username = present(submission.username);
    let (secret, old) = match kind {
        FormKind::Change => (present(submission.new_password), present(submission.password)),
        FormKind::Login | FormKind::Signup => (present(submission.password), None),
    };
    let Some(secret) = secret else {
        return SaveOffer::Nothing;
    };
    // 확인 칸이 다르면 사이트도 거절할 제출이다.
    if present(submission.confirm).is_some_and(|c| c != secret) {
        return SaveOffer::Nothing;
    }
    let draft = saved.iter().find(|s| {
        s.draft
            && s.password == Some(secret)
            && (username.is_none() || s.username.is_none() || same_user(s.username, username))
    });
    if let Some(draft) = draft {
        return SaveOffer::FinishDraft {
            item: draft.item.to_owned(),
        };
    }
    let accounts: Vec<&Saved<'_>> = saved.iter().filter(|s| !s.draft).collect();
    let user_fits = |s: &&&Saved<'_>| username.is_none() || same_user(s.username, username);
    let had_old = |s: &&&Saved<'_>| old.is_some_and(|old| s.password == Some(old));
    // 같은 아이디와 비밀번호가 이미 어딘가 있으면 묻지 않는다. 변경 폼은 옛 비밀번호로 고칠 계정을 찾을 수 있으면
    // 다른 계정의 비밀번호와 같아도 그 계정을 고친다.
    let changing = accounts.iter().any(|s| user_fits(&s) && had_old(&s));
    if !changing
        && accounts
            .iter()
            .any(|s| s.password == Some(secret) && user_fits(&s))
    {
        return SaveOffer::Nothing;
    }
    // 같은 아이디 계정이 여럿이면 옛 비밀번호가 맞는 쪽을 고친다.
    let target = accounts
        .iter()
        .find(|s| same_user(s.username, username) && had_old(s))
        .or_else(|| accounts.iter().find(|s| same_user(s.username, username)))
        .or_else(|| accounts.iter().find(|s| had_old(s)))
        .or(match (username, kind, accounts.as_slice()) {
            (None, FormKind::Login | FormKind::Change, [only]) => Some(only),
            _ => None,
        });
    match target {
        Some(s) if s.password == Some(secret) => SaveOffer::Nothing,
        Some(s) => SaveOffer::UpdatePassword {
            item: s.item.to_owned(),
        },
        None => SaveOffer::SaveNew,
    }
}

#[cfg(test)]
mod tests {
    use super::{FormKind, SaveOffer, Saved, Submission, decide};

    const SAVED: [Saved<'static>; 2] = [
        Saved {
            item: "a",
            username: Some("Ryu@example.com"),
            password: Some("old-1"),
            draft: false,
        },
        Saved {
            item: "b",
            username: Some("work"),
            password: Some("old-2"),
            draft: false,
        },
    ];

    fn login(user: Option<&'static str>, password: &'static str) -> Submission<'static> {
        Submission {
            username: user,
            password: Some(password),
            ..Submission::default()
        }
    }

    #[test]
    fn a_change_picks_the_same_username_account_whose_password_it_replaces() {
        let saved = [
            Saved {
                item: "a",
                username: Some("admin"),
                password: Some("x"),
                draft: false,
            },
            Saved {
                item: "b",
                username: Some("admin"),
                password: Some("y"),
                draft: false,
            },
        ];
        let change = Submission {
            username: Some("admin"),
            password: Some("y"),
            new_password: Some("z"),
            confirm: None,
        };
        assert_eq!(
            decide(FormKind::Change, &change, &saved),
            SaveOffer::UpdatePassword { item: "b".into() }
        );
    }

    #[test]
    fn a_change_without_a_username_follows_the_old_password() {
        let change = Submission {
            username: None,
            password: Some("old-2"),
            new_password: Some("old-1"),
            confirm: None,
        };
        assert_eq!(
            decide(FormKind::Change, &change, &SAVED),
            SaveOffer::UpdatePassword { item: "b".into() }
        );
    }

    #[test]
    fn login_saves_updates_or_skips() {
        assert_eq!(
            decide(FormKind::Login, &login(Some("ryu@example.com"), "old-1"), &SAVED),
            SaveOffer::Nothing
        );
        assert_eq!(
            decide(FormKind::Login, &login(Some("ryu@example.com"), "new"), &SAVED),
            SaveOffer::UpdatePassword { item: "a".into() }
        );
        assert_eq!(
            decide(FormKind::Login, &login(Some("other"), "x"), &SAVED),
            SaveOffer::SaveNew
        );
        assert_eq!(
            decide(FormKind::Login, &login(None, "x"), &SAVED),
            SaveOffer::SaveNew
        );
        assert_eq!(
            decide(FormKind::Login, &login(None, "x"), &SAVED[..1]),
            SaveOffer::UpdatePassword { item: "a".into() }
        );
    }

    #[test]
    fn change_finds_the_account_by_old_password() {
        let change = Submission {
            password: Some("old-2"),
            new_password: Some("n3w"),
            confirm: Some("n3w"),
            ..Submission::default()
        };
        assert_eq!(
            decide(FormKind::Change, &change, &SAVED),
            SaveOffer::UpdatePassword { item: "b".into() }
        );
        let typo = Submission {
            confirm: Some("n3W"),
            ..change
        };
        assert_eq!(decide(FormKind::Change, &typo, &SAVED), SaveOffer::Nothing);
    }

    #[test]
    fn signup_finishes_the_draft() {
        let draft = Saved {
            item: "d",
            username: None,
            password: Some("gen"),
            draft: true,
        };
        let signup = Submission {
            username: Some("new-user"),
            password: Some("gen"),
            confirm: Some("gen"),
            ..Submission::default()
        };
        assert_eq!(
            decide(FormKind::Signup, &signup, &[SAVED[0], draft]),
            SaveOffer::FinishDraft { item: "d".into() }
        );
        assert_eq!(decide(FormKind::Signup, &signup, &SAVED), SaveOffer::SaveNew);
    }

    #[test]
    fn any_account_with_the_same_password_is_enough() {
        let saved = [
            Saved {
                item: "a",
                username: Some("admin"),
                password: Some("one"),
                draft: false,
            },
            Saved {
                item: "b",
                username: Some("admin"),
                password: Some("two"),
                draft: false,
            },
        ];
        let submission = Submission {
            username: Some("admin"),
            password: Some("two"),
            new_password: None,
            confirm: None,
        };
        assert_eq!(decide(FormKind::Login, &submission, &saved), SaveOffer::Nothing);
    }
}
