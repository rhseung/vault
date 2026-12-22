use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    color: BTreeMap<String, Color>,
    font: BTreeMap<String, Font>,
    space: BTreeMap<String, u32>,
    size: BTreeMap<String, u32>,
    radius: BTreeMap<String, u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Color {
    light: String,
    dark: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Font {
    size: u32,
    weight: Weight,
    #[serde(default)]
    tabular: bool,
    #[serde(default)]
    mono: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl Weight {
    fn css(self) -> u32 {
        match self {
            Self::Regular => 400,
            Self::Medium => 500,
            Self::Semibold => 600,
            Self::Bold => 700,
        }
    }

    fn swift(self) -> &'static str {
        match self {
            Self::Regular => "regular",
            Self::Medium => "medium",
            Self::Semibold => "semibold",
            Self::Bold => "bold",
        }
    }
}

pub const SANS: &str = "-apple-system, BlinkMacSystemFont, \"SF Pro Text\", \"Apple SD Gothic Neo\", \"Pretendard GOV\", system-ui, sans-serif";
pub const MONO: &str = "\"Paper Mono\", ui-monospace, monospace";

pub fn load(path: &Path) -> Result<Tokens, Box<dyn Error>> {
    let tokens: Tokens = toml::from_str(&fs::read_to_string(path)?)?;
    for (name, color) in &tokens.color {
        for value in [&color.light, &color.dark] {
            if !is_hex_color(value) {
                return Err(format!("color `{name}`: `{value}` is not #RRGGBB or #RRGGBBAA").into());
            }
        }
    }
    for (name, font) in &tokens.font {
        if font.mono && font.tabular {
            return Err(format!("font `{name}`: mono fonts are already fixed width").into());
        }
    }
    Ok(tokens)
}

fn is_hex_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()))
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
    let _ = writeln!(light, "  --font-sans: {SANS};");
    let _ = writeln!(light, "  --font-mono: {MONO};");
    for (name, font) in &tokens.font {
        let _ = writeln!(light, "  --font-{name}-size: {}px;", font.size);
        let _ = writeln!(light, "  --font-{name}-weight: {};", font.weight.css());
    }
    for (group, values) in [
        ("space", &tokens.space),
        ("size", &tokens.size),
        ("radius", &tokens.radius),
    ] {
        for (name, value) in values {
            let _ = writeln!(light, "  --{group}-{name}: {value}px;");
        }
    }
    let mut classes = String::new();
    for (name, font) in &tokens.font {
        let family = if font.mono {
            "var(--font-mono)"
        } else {
            "var(--font-sans)"
        };
        let numeric = if font.tabular {
            "\n  font-variant-numeric: tabular-nums;"
        } else {
            ""
        };
        let _ = writeln!(
            classes,
            "\n.text-{name} {{\n  font-family: {family};\n  font-size: var(--font-{name}-size);\n  font-weight: var(--font-{name}-weight);{numeric}\n}}"
        );
    }
    format!(
        "/* cargo xtask gen이 catalog/design/tokens.toml에서 만든다. 손으로 고치지 않는다. */\n\n\
         :root,\n:host {{\n{light}}}\n\n@media (prefers-color-scheme: dark) {{\n  :root,\n  :host {{\n{dark}  }}\n}}\n{classes}"
    )
}

fn swift_numbers(body: &mut String, name: &str, values: &BTreeMap<String, u32>) {
    let _ = writeln!(body, "\n    public enum {name} {{");
    for (key, value) in values {
        let _ = writeln!(body, "        public static let {}: Double = {value}", camel(key));
    }
    let _ = writeln!(body, "    }}");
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
    let _ = writeln!(body, "    }}\n\n    public enum Fonts {{");
    for (name, font) in &tokens.font {
        let _ = writeln!(
            body,
            "        public static let {} = Token.Font(size: {}, weight: .{}, tabular: {}, mono: {})",
            camel(name),
            font.size,
            font.weight.swift(),
            font.tabular,
            font.mono
        );
    }
    let _ = writeln!(body, "    }}");
    swift_numbers(&mut body, "Space", &tokens.space);
    swift_numbers(&mut body, "Size", &tokens.size);
    swift_numbers(&mut body, "Radius", &tokens.radius);
    format!(
        "// cargo xtask gen이 catalog/design/tokens.toml에서 만든다. 손으로 고치지 않는다.\n\npublic enum Tokens {{\n{body}}}\n"
    )
}
