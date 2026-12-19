use std::io::{self, Write};
use std::process::ExitCode;

use rand_core::{TryCryptoRng, TryRng};
use serde_json::json;
use vault_autofill::password::{self, Policy, Style};

use crate::output;

struct OsRng;

impl TryRng for OsRng {
    type Error = getrandom::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        getrandom::u32()
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        getrandom::u64()
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        getrandom::fill(dst)
    }
}

impl TryCryptoRng for OsRng {}

#[derive(Debug, Default)]
pub struct Options<'a> {
    pub rules: Option<&'a str>,
    pub site: Option<&'a str>,
    pub length: Option<usize>,
    pub words: Option<usize>,
    pub pin: Option<usize>,
    pub no_ambiguous: bool,
    pub json: bool,
    pub no_newline: bool,
}

pub fn run(options: &Options<'_>) -> ExitCode {
    let style = if let Some(length) = options.pin {
        Style::Pin { length }
    } else if let Some(words) = options.words {
        Style::Memorable { words }
    } else {
        let policy = match options.rules {
            Some(rules) => match password::parse(rules, options.length.unwrap_or(20)) {
                Ok(policy) => policy,
                Err(error) => return output::fail("usage", &error.to_string(), 2),
            },
            None => match options.site.and_then(password::sites::rules_for) {
                Some(rules) => password::parse(rules, options.length.unwrap_or(20)).unwrap_or_default(),
                None => Policy::default(),
            },
        };
        let policy = match options.length {
            Some(length) => policy.with_length(length),
            None => policy,
        };
        Style::Random(if options.no_ambiguous {
            policy.without_ambiguous()
        } else {
            policy
        })
    };
    let Ok(secret) = password::generate(&style, &mut OsRng) else {
        return output::fail("internal", "could not generate a password that fits the rules", 1);
    };
    if options.json {
        return output::print(&json!({ "password": secret.expose() }));
    }
    let mut out = io::stdout().lock();
    let newline = if options.no_newline { "" } else { "\n" };
    match write!(out, "{}{newline}", secret.expose()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
