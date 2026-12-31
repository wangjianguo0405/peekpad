//! 软件更新：偏好、GitHub Releases 读取与版本比较（对应 SheetLens autoUpdate/update）。
//!
//! 检查与发布记录通过系统 curl 访问 GitHub 公共 API；下载安装仍交给 Releases 页面。

use std::process::Command;

pub const RELEASES_API: &str =
    "https://api.github.com/repos/wangjianguo0405/peekpad/releases?per_page=15";
pub const UPDATE_INTERVAL_HOURS: [u32; 4] = [1, 4, 12, 24];
pub const DEFAULT_UPDATE_INTERVAL_HOURS: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UpdatePreferences {
    pub check: bool,
    pub interval_hours: u32,
    pub download: bool,
}

impl Default for UpdatePreferences {
    fn default() -> Self {
        Self {
            check: true,
            interval_hours: DEFAULT_UPDATE_INTERVAL_HOURS,
            download: true,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReleaseNote {
    pub version: String,
    pub published: Option<String>,
    pub notes: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
}

#[derive(Clone, Default, Debug)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    pub checked: bool,
    pub loading_releases: bool,
    pub releases: Option<Vec<ReleaseNote>>,
    pub releases_error: Option<String>,
    pub latest: Option<ReleaseNote>,
    pub opened_release: Option<String>,
    pub error: Option<String>,
}

/// 把 ISO 日期（`2026-01-02T...`）压成日期部分。
pub fn short_date(published: &str) -> String {
    published.chars().take(10).collect()
}

/// 按点分数字比较版本；忽略前导 `v` 与预发布后缀。
pub fn is_newer_version(a: &str, b: &str) -> bool {
    fn parts(text: &str) -> Vec<u64> {
        text.trim_start_matches('v')
            .split(['.', '-', '+'])
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect()
    }
    let left = parts(a);
    let right = parts(b);
    for index in 0..left.len().max(right.len()) {
        let l = left.get(index).copied().unwrap_or(0);
        let r = right.get(index).copied().unwrap_or(0);
        if l != r {
            return l > r;
        }
    }
    false
}

/// 解析 GitHub Releases API 返回的 JSON 数组（跳过草稿和预发布，保持新到旧顺序）。
pub fn parse_releases(raw: &str) -> Result<Vec<ReleaseNote>, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| format!("invalid release list: {err}"))?;
    let rows = value
        .as_array()
        .ok_or_else(|| "release list is not an array".to_owned())?;
    let mut out = Vec::new();
    for row in rows {
        if row.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
            || row.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false)
        {
            continue;
        }
        let Some(tag) = row.get("tag_name").and_then(|v| v.as_str()) else {
            continue;
        };
        let version = tag.trim_start_matches('v').to_owned();
        let published = row
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        let notes = row.get("body").and_then(|v| v.as_str()).map(str::to_owned);
        out.push(ReleaseNote {
            version,
            published,
            notes,
        });
    }
    Ok(out)
}

/// 在后台线程执行：调用系统 curl 拉取 Releases 列表。
pub fn fetch_releases_blocking() -> Result<Vec<ReleaseNote>, String> {
    let mut command = Command::new("curl");
    command.args([
        "-sSL",
        "--max-time",
        "15",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: Peekpad",
        "-w",
        "\n%{http_code}",
        RELEASES_API,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|err| format!("could not run curl: {err}"))?;
    if !output.status.success() {
        let code = output
            .status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "error".to_owned());
        return Err(format!("GitHub answered {code}"));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (body, status) = text
        .rsplit_once('\n')
        .map(|(body, status)| (body, status.trim()))
        .unwrap_or((text.as_ref(), ""));
    if status != "200" {
        return Err(format!("GitHub answered {status}"));
    }
    parse_releases(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_dotted_versions() {
        assert!(is_newer_version("1.10.0", "1.9.9"));
        assert!(is_newer_version("v1.0.1", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.1"));
    }

    #[test]
    fn parses_release_rows_and_skips_drafts() {
        let raw = r#"[
            {"tag_name":"v0.2.0","published_at":"2026-01-02T00:00:00Z","body":"notes","draft":false,"prerelease":false},
            {"tag_name":"v0.3.0-rc","published_at":null,"body":null,"draft":false,"prerelease":true},
            {"tag_name":"v0.1.0","published_at":null,"body":null,"draft":true,"prerelease":false},
            {"tag_name":"0.1.0","published_at":"2025-12-01T00:00:00Z","body":null,"draft":false,"prerelease":false}
        ]"#;
        let rows = parse_releases(raw).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].version, "0.2.0");
        assert_eq!(rows[0].published.as_deref(), Some("2026-01-02T00:00:00Z"));
        assert_eq!(short_date(rows[0].published.as_deref().unwrap()), "2026-01-02");
        assert_eq!(rows[1].version, "0.1.0");
        assert_eq!(rows[1].notes, None);
    }
}
