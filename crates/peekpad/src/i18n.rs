//! 界面多语言：简体中文 / English / 日本語（与 SheetLens 相同的 3 种语言）。
//!
//! 词条数据来自 `locales/{zh-CN,en,ja}.json`（与 SheetLens 词条对齐，产品名改为 Peekpad）。
//! 代码里用英文词条 key 查找：`t("welcome.open")`；带参数的短语用 `t_fmt("sheets.count_other", &[&n])`，
//! 三种语言 JSON 使用同一套 key 与 `{}` 占位符。
//! 当前语言存放在线程局部（GPUI 界面在单线程更新，测试也能按线程隔离）。

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Locale {
    #[default]
    ZhCn,
    En,
    Ja,
}

pub const LOCALES: [Locale; 3] = [Locale::ZhCn, Locale::En, Locale::Ja];

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::En => "en",
            Locale::Ja => "ja",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Locale::ZhCn => "简体中文",
            Locale::En => "English",
            Locale::Ja => "日本語",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "zh-CN" | "zh" => Some(Locale::ZhCn),
            "en" => Some(Locale::En),
            "ja" => Some(Locale::Ja),
            _ => None,
        }
    }

    /// 从系统区域标签（如 `ja-JP`、`en-US`、`zh-CN`）推断界面语言，不支持的区域回落到简体中文。
    pub fn from_system_tag(tag: &str) -> Self {
        let lower = tag.to_lowercase();
        if lower.starts_with("ja") {
            Locale::Ja
        } else if lower.starts_with("en") {
            Locale::En
        } else if lower.starts_with("zh") {
            Locale::ZhCn
        } else {
            Locale::ZhCn
        }
    }

    /// 本机系统界面语言：优先 Windows 区域设置（LocaleName / Locale），否则读 LANG/LC_ALL。
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            use winreg::RegKey;
            use winreg::enums::HKEY_CURRENT_USER;
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            if let Ok(key) = hkcu.open_subkey("Control Panel\\International") {
                if let Ok(name) = key.get_value::<String, _>("LocaleName") {
                    return Locale::from_system_tag(&name);
                }
                if let Ok(lcid) = key.get_value::<String, _>("Locale") {
                    let tag = match lcid.as_str() {
                        "00000411" => "ja-JP",
                        "00000409" | "00000809" => "en-US",
                        "00000804" | "00000404" => "zh-CN",
                        _ => "",
                    };
                    if !tag.is_empty() {
                        return Locale::from_system_tag(tag);
                    }
                }
            }
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(key) {
                if !value.is_empty() {
                    return Locale::from_system_tag(&value);
                }
            }
        }
        Locale::ZhCn
    }
}

thread_local! {
    static CURRENT: Cell<Locale> = const { Cell::new(Locale::ZhCn) };
}

pub fn set_locale(locale: Locale) {
    CURRENT.with(|current| current.set(locale));
}

pub fn current_locale() -> Locale {
    CURRENT.with(|current| current.get())
}

struct Maps {
    zh: HashMap<String, String>,
    en: HashMap<String, String>,
    ja: HashMap<String, String>,
}

fn flatten(value: &Value, prefix: &str, out: &mut HashMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(value, &path, out);
            }
        }
        Value::String(text) => {
            out.insert(prefix.to_owned(), text.clone());
        }
        _ => {}
    }
}

fn load(json: &str) -> HashMap<String, String> {
    let value: Value = serde_json::from_str(json).expect("valid locale json");
    let mut out = HashMap::new();
    flatten(&value, "", &mut out);
    out
}

fn maps() -> &'static Maps {
    static MAPS: OnceLock<Maps> = OnceLock::new();
    MAPS.get_or_init(|| Maps {
        zh: load(include_str!("../locales/zh-CN.json")),
        en: load(include_str!("../locales/en.json")),
        ja: load(include_str!("../locales/ja.json")),
    })
}

/// 按英文词条 key 翻译当前语言（缺失时回退英文，再回退 key 本身）。
pub fn t(key: &str) -> String {
    let maps = maps();
    let dict = match current_locale() {
        Locale::ZhCn => &maps.zh,
        Locale::En => &maps.en,
        Locale::Ja => &maps.ja,
    };
    if let Some(text) = dict.get(key) {
        text.clone()
    } else if let Some(text) = maps.en.get(key) {
        text.clone()
    } else {
        key.to_owned()
    }
}

/// 按 key 翻译后用参数依次替换文案里的 `{}` 占位符。
pub fn t_fmt(key: &str, args: &[&str]) -> String {
    let mut out = t(key);
    for arg in args {
        if let Some(pos) = out.find("{}") {
            out.replace_range(pos..pos + 2, arg);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_locales_share_keys_and_placeholder_counts() {
        let maps = maps();
        let mut zh: Vec<&String> = maps.zh.keys().collect();
        let mut en: Vec<&String> = maps.en.keys().collect();
        let mut ja: Vec<&String> = maps.ja.keys().collect();
        zh.sort();
        en.sort();
        ja.sort();
        assert_eq!(zh, en, "zh/en key sets differ");
        assert_eq!(zh, ja, "zh/ja key sets differ");
        for key in zh {
            let base = maps.zh[key].matches("{}").count();
            assert_eq!(base, maps.en[key].matches("{}").count(), "placeholder count differs for {key}");
            assert_eq!(base, maps.ja[key].matches("{}").count(), "placeholder count differs for {key}");
        }
    }
}
