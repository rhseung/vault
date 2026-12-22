use serde::Serialize;

use super::Text;

// 셸 플러그인: 어떤 실행 파일에, 항목의 어떤 칸을, 어떤 환경 변수나 임시 파일로 넘길지.
#[derive(Debug, Serialize)]
pub struct ShellPluginSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub executable: &'static str,
    pub item_type: &'static str,
    pub env: &'static [PluginEnvSpec],
    pub files: &'static [PluginFileSpec],
}

#[derive(Debug, Serialize)]
pub struct PluginEnvSpec {
    pub name: &'static str,
    pub field: &'static str,
    // 타입에 없는 칸이면 사용자가 만들 사용자 정의 칸의 이름.
    pub label: Option<Text>,
}

#[derive(Debug, Serialize)]
pub struct PluginFileSpec {
    pub env: &'static str,
    pub field: &'static str,
    pub base: Option<&'static str>,
    pub template: &'static str,
}
