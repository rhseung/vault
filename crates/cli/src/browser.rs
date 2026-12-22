use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::output;

const IDENTITY: &str = include_str!("../../../extension/identity.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Chromium,
    Firefox,
}

#[derive(Debug)]
struct Browser {
    id: &'static str,
    family: Family,
    mac: Option<&'static str>,
    linux: Option<&'static str>,
}

const BROWSERS: &[Browser] = &[
    Browser {
        id: "chrome",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Google/Chrome"),
        linux: Some(".config/google-chrome"),
    },
    Browser {
        id: "chrome-beta",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Google/Chrome Beta"),
        linux: Some(".config/google-chrome-beta"),
    },
    Browser {
        id: "chrome-canary",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Google/Chrome Canary"),
        linux: None,
    },
    Browser {
        id: "chromium",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Chromium"),
        linux: Some(".config/chromium"),
    },
    Browser {
        id: "brave",
        family: Family::Chromium,
        mac: Some("Library/Application Support/BraveSoftware/Brave-Browser"),
        linux: Some(".config/BraveSoftware/Brave-Browser"),
    },
    Browser {
        id: "edge",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Microsoft Edge"),
        linux: Some(".config/microsoft-edge"),
    },
    Browser {
        id: "arc",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Arc/User Data"),
        linux: None,
    },
    Browser {
        id: "vivaldi",
        family: Family::Chromium,
        mac: Some("Library/Application Support/Vivaldi"),
        linux: Some(".config/vivaldi"),
    },
    Browser {
        id: "firefox",
        family: Family::Firefox,
        mac: Some("Library/Application Support/Mozilla"),
        linux: Some(".mozilla"),
    },
];

#[derive(Debug)]
struct Identity {
    host: String,
    chrome_id: String,
    gecko_id: String,
}

fn identity() -> Identity {
    let parsed: Value = serde_json::from_str(IDENTITY).unwrap_or_default();
    let field = |name: &str| {
        parsed
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Identity {
        host: field("host"),
        chrome_id: field("chrome_id"),
        gecko_id: field("gecko_id"),
    }
}

impl Browser {
    fn profile(&self, home: &Path) -> Option<PathBuf> {
        let relative = if cfg!(target_os = "macos") {
            self.mac
        } else {
            self.linux
        };
        relative.map(|relative| home.join(relative))
    }

    // 다른 앱이 매니페스트를 깔면서 브라우저 폴더만 만들어 두는 경우가 있어, 브라우저가 직접 쓰는 파일로 판단한다.
    fn installed(&self, home: &Path) -> bool {
        match self.family {
            Family::Chromium => self
                .profile(home)
                .is_some_and(|profile| profile.join("Local State").is_file()),
            Family::Firefox if cfg!(target_os = "macos") => home
                .join("Library/Application Support/Firefox/profiles.ini")
                .is_file(),
            Family::Firefox => home.join(".mozilla/firefox/profiles.ini").is_file(),
        }
    }

    fn manifest_path(&self, home: &Path, host: &str) -> Option<PathBuf> {
        let folder = match self.family {
            Family::Chromium => "NativeMessagingHosts",
            Family::Firefox if cfg!(target_os = "macos") => "NativeMessagingHosts",
            Family::Firefox => "native-messaging-hosts",
        };
        self.profile(home)
            .map(|profile| profile.join(folder).join(format!("{host}.json")))
    }

    fn manifest(&self, identity: &Identity, program: &Path, extension_id: Option<&str>) -> Value {
        let mut manifest = json!({
            "name": identity.host,
            "description": "Vault",
            "path": program,
            "type": "stdio",
        });
        match self.family {
            Family::Chromium => {
                let id = extension_id.unwrap_or(&identity.chrome_id);
                manifest["allowed_origins"] = json!([format!("chrome-extension://{id}/")]);
            }
            Family::Firefox => manifest["allowed_extensions"] = json!([identity.gecko_id]),
        }
        manifest
    }
}

#[derive(Debug, Default)]
pub struct Options<'a> {
    pub browsers: Vec<&'a str>,
    pub host: Option<&'a str>,
    pub extension_id: Option<&'a str>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

// 앱 번들에서는 CLI가 Contents/Helpers에, 호스트가 Contents/MacOS에 있다.
fn host_beside(exe: &Path) -> PathBuf {
    let sibling = exe.with_file_name("vault-native-host");
    let bundled = exe
        .parent()
        .and_then(Path::parent)
        .map(|contents| contents.join("MacOS/vault-native-host"));
    match bundled {
        Some(bundled) if !sibling.is_file() && bundled.is_file() => bundled,
        _ => sibling,
    }
}

fn default_host() -> io::Result<PathBuf> {
    Ok(host_beside(&std::env::current_exe()?.canonicalize()?))
}

fn chosen<'a>(names: &[&str], home: &Path) -> Result<Vec<&'a Browser>, String> {
    if names.is_empty() {
        return Ok(BROWSERS
            .iter()
            .filter(|browser| browser.installed(home))
            .collect());
    }
    names
        .iter()
        .map(|name| {
            BROWSERS
                .iter()
                .find(|browser| browser.id == *name)
                .ok_or_else(|| format!("unknown browser `{name}`"))
        })
        .collect()
}

pub fn install(options: &Options) -> ExitCode {
    let Some(home) = home() else {
        return output::fail("usage", "set HOME", 2);
    };
    let program = match options.host.map(PathBuf::from).map_or_else(default_host, Ok) {
        Ok(program) if program.is_absolute() => program,
        Ok(_) => return output::fail("usage", "--host must be an absolute path", 2),
        Err(error) => return output::fail("io", &error.to_string(), 1),
    };
    if !program.is_file() {
        return output::fail(
            "not_found",
            &format!("no native host at {}", program.display()),
            1,
        );
    }
    let browsers = match chosen(&options.browsers, &home) {
        Ok(browsers) => browsers,
        Err(message) => return output::fail("usage", &message, 2),
    };
    let identity = identity();
    let mut installed = Vec::new();
    for browser in browsers {
        let Some(path) = browser.manifest_path(&home, &identity.host) else {
            continue;
        };
        let manifest = browser.manifest(&identity, &program, options.extension_id);
        if let Err(error) = write(&path, &manifest) {
            return output::fail("io", &format!("{}: {error}", path.display()), 1);
        }
        installed.push(json!({ "browser": browser.id, "manifest": path }));
    }
    output::print(&json!({ "installed": installed, "host": program }))
}

fn write(path: &Path, manifest: &Value) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut text = serde_json::to_string_pretty(manifest).map_err(io::Error::other)?;
    text.push('\n');
    fs::write(path, text)
}

pub fn uninstall(names: &[&str]) -> ExitCode {
    let Some(home) = home() else {
        return output::fail("usage", "set HOME", 2);
    };
    let browsers = match chosen(names, &home) {
        Ok(browsers) => browsers,
        Err(message) => return output::fail("usage", &message, 2),
    };
    let identity = identity();
    let mut removed = Vec::new();
    for browser in browsers {
        let Some(path) = browser.manifest_path(&home, &identity.host) else {
            continue;
        };
        match fs::remove_file(&path) {
            Ok(()) => removed.push(json!(browser.id)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return output::fail("io", &format!("{}: {error}", path.display()), 1),
        }
    }
    output::print(&json!({ "removed": removed }))
}

pub fn status() -> ExitCode {
    let Some(home) = home() else {
        return output::fail("usage", "set HOME", 2);
    };
    let identity = identity();
    let browsers: Vec<Value> = BROWSERS
        .iter()
        .filter_map(|browser| {
            let path = browser.manifest_path(&home, &identity.host)?;
            let host = fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|manifest| manifest.get("path").and_then(Value::as_str).map(PathBuf::from));
            Some(json!({
                "browser": browser.id,
                "present": browser.installed(&home),
                "registered": host.is_some(),
                "host_exists": host.as_deref().is_some_and(Path::is_file),
            }))
        })
        .collect();
    output::print(&json!({ "extension": identity.chrome_id, "browsers": browsers }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_id_comes_from_the_manifest_key() {
        use base64::Engine;
        use sha2::Digest;
        let parsed: Value = serde_json::from_str(IDENTITY).unwrap_or_default();
        let key = parsed["key"].as_str().unwrap_or_default();
        let der = base64::engine::general_purpose::STANDARD
            .decode(key)
            .unwrap_or_default();
        let digest = sha2::Sha256::digest(&der);
        let id: String = digest[..16]
            .iter()
            .flat_map(|byte| [byte >> 4, byte & 0xf])
            .map(|nibble| char::from(b'a' + nibble))
            .collect();
        assert_eq!(id, identity().chrome_id);
    }

    #[test]
    fn finds_the_host_from_the_bundled_cli() -> io::Result<()> {
        let contents = std::env::temp_dir().join(format!("vault-bundle-{}", std::process::id()));
        for folder in ["MacOS", "Helpers"] {
            fs::create_dir_all(contents.join(folder))?;
        }
        let host = contents.join("MacOS/vault-native-host");
        fs::write(&host, "")?;
        let found = host_beside(&contents.join("Helpers/vault"));
        fs::remove_dir_all(&contents)?;
        assert_eq!(found, host);
        Ok(())
    }

    #[test]
    fn manifests_allow_only_our_extension() {
        let identity = identity();
        let program = Path::new("/Applications/Vault.app/Contents/MacOS/vault-native-host");
        let chrome = BROWSERS[0].manifest(&identity, program, None);
        assert_eq!(
            chrome["allowed_origins"][0],
            format!("chrome-extension://{}/", identity.chrome_id)
        );
        assert_eq!(chrome["type"], "stdio");
        let firefox = BROWSERS
            .iter()
            .find(|b| b.family == Family::Firefox)
            .map(|b| b.manifest(&identity, program, None));
        assert_eq!(
            firefox.map(|m| m["allowed_extensions"][0].clone()),
            Some(json!("vault@rhseung.me"))
        );
    }

    #[test]
    fn installs_only_for_browsers_that_exist() {
        let home = std::env::temp_dir().join(format!("vault-browser-{}", std::process::id()));
        for profile in [".config/chromium", "Library/Application Support/Chromium"] {
            let _ = fs::create_dir_all(home.join(profile));
            let _ = fs::write(home.join(profile).join("Local State"), "{}");
        }
        let _ = fs::create_dir_all(home.join(".config/vivaldi/NativeMessagingHosts"));
        let _ = fs::create_dir_all(home.join("Library/Application Support/Vivaldi/NativeMessagingHosts"));
        let found: Vec<_> = chosen(&[], &home)
            .unwrap_or_default()
            .iter()
            .map(|b| b.id)
            .collect();
        assert_eq!(found, vec!["chromium"]);
        assert!(chosen(&["netscape"], &home).is_err());
        let _ = fs::remove_dir_all(&home);
    }
}
