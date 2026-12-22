use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use serde_json::{Map, Value};

// 헬퍼는 샌드박스 밖, 맥 앱은 안이라 같은 설정 파일을 볼 수 없다. 데몬이 단축키를 맡아 둔다.
#[derive(Debug, Default)]
pub(crate) struct Shortcuts {
    file: Option<PathBuf>,
    keys: Map<String, Value>,
}

const NAMES: [&str; 2] = ["fill", "palette"];

impl Shortcuts {
    pub fn open(&mut self, file: PathBuf) -> io::Result<()> {
        match std::fs::read(&file) {
            Ok(bytes) => self.keys = serde_json::from_slice(&bytes).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        self.file = Some(file);
        Ok(())
    }

    pub fn get(&self) -> Value {
        Value::Object(self.keys.clone())
    }

    // 이름마다 { key, modifiers } 또는 null(끔)이다. 키 코드와 수식키는 Carbon 값을 그대로 둔다.
    pub fn set(&mut self, input: &Value) -> Result<(), String> {
        let Some(object) = input.as_object() else {
            return Err("give the shortcuts as an object".into());
        };
        for (name, key) in object {
            if !NAMES.contains(&name.as_str()) {
                return Err(format!("unknown shortcut `{name}`"));
            }
            let valid = key.is_null()
                || (key.get("key").and_then(Value::as_u64).is_some_and(|k| k < 256)
                    && key
                        .get("modifiers")
                        .and_then(Value::as_u64)
                        .is_some_and(|m| m < 65_536));
            if !valid {
                return Err(format!("`{name}` needs a key and modifiers"));
            }
        }
        for (name, key) in object {
            self.keys.insert(name.clone(), key.clone());
        }
        self.save().map_err(|_| "could not save the shortcuts".to_owned())
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let tmp = file.with_extension("json.tmp");
        let out = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        serde_json::to_writer(out, &self.keys).map_err(io::Error::other)?;
        std::fs::rename(tmp, file)
    }
}
