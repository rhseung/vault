use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Tokens {
    color: BTreeMap<String, Color>,
    space: BTreeMap<String, u32>,
    radius: BTreeMap<String, u32>,
}

#[derive(Debug, Deserialize)]
struct Color {
    light: String,
    dark: String,
}

pub fn load(path: &Path) -> Result<Tokens, Box<dyn Error>> {
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

fn camel(kebab: &str) -> String {
    let mut parts = kebab.split('-');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |mut name, part| {
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            name.push(c.to_ascii_uppercase());
            name.push_str(chars.as_str());
        }
        name
    })
}

pub fn css(tokens: &Tokens) -> String {
    let mut light = String::new();
    let mut dark = String::new();
    for (name, color) in &tokens.color {
        let _ = writeln!(light, "  --color-{name}: {};", color.light);
        let _ = writeln!(dark, "    --color-{name}: {};", color.dark);
    }
    for (name, value) in &tokens.space {
        let _ = writeln!(light, "  --space-{name}: {value}px;");
    }
    for (name, value) in &tokens.radius {
        let _ = writeln!(light, "  --radius-{name}: {value}px;");
    }
    format!(
        "/* cargo xtask gen이 catalog/design/tokens.toml에서 만든다. 손으로 고치지 않는다. */\n\n\
         :root {{\n{light}}}\n\n@media (prefers-color-scheme: dark) {{\n  :root {{\n{dark}  }}\n}}\n"
    )
}

pub fn swift(tokens: &Tokens) -> String {
    let mut body = String::new();
    let _ = writeln!(body, "    public enum Colors {{");
    for (name, color) in &tokens.color {
        let _ = writeln!(
            body,
            "        public static let {} = Token.Color(light: \"{}\", dark: \"{}\")",
            camel(name),
            color.light,
            color.dark
        );
    }
    let _ = writeln!(body, "    }}\n\n    public enum Space {{");
    for (name, value) in &tokens.space {
        let _ = writeln!(
            body,
            "        public static let {}: Double = {value}",
            camel(name)
        );
    }
    let _ = writeln!(body, "    }}\n\n    public enum Radius {{");
    for (name, value) in &tokens.radius {
        let _ = writeln!(
            body,
            "        public static let {}: Double = {value}",
            camel(name)
        );
    }
    let _ = writeln!(body, "    }}");
    format!(
        "// cargo xtask gen이 catalog/design/tokens.toml에서 만든다. 손으로 고치지 않는다.\n\npublic enum Tokens {{\n{body}}}\n"
    )
}
