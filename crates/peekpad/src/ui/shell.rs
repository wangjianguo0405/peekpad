//! 系统外壳动作：默认程序打开、用指定程序打开、打开文件位置、列出本机打开方式。
//! 行为对应 SheetLens 的 `openers.rs`（“新窗口”已改为进程内开窗，见 `app::open_peekpad_window`）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opener {
    pub name: String,
    pub exe: String,
}

/// 打开方式子菜单里的程序：启动时扫描并缓存（文件类型在应用运行期间不变）。
pub fn list_openers(path: &Path) -> Vec<Opener> {
    let Some(ext) = extension_of(path) else {
        return Vec::new();
    };
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<Opener>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(found) = guard.get(&ext) {
            return found.clone();
        }
    }
    let found = scan(path);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(ext, found.clone());
    }
    found
}

fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| format!(".{}", ext.to_lowercase()))
}

/// 用系统默认关联程序打开文件或文件夹。
pub fn open_default(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// 用指定程序打开文件（路径作为第一个参数，同 SheetLens `open_with`）。
pub fn open_with(path: &Path, exe: &str) -> Result<(), String> {
    std::process::Command::new(exe)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// 在文件管理器中打开文件所在位置（选中文件）；文件夹则直接打开它。
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let arg = format!("/select,\"{}\"", path.display());
        std::process::Command::new("explorer.exe")
            .raw_arg(arg)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(not(windows))]
    {
        let parent = path.parent().unwrap_or(path);
        open_default(parent)
    }
}

/// 稍后在资源管理器里打开该文件夹（与 reveal 不同：直接打开目录本身）。
pub fn open_in_explorer(path: &Path) -> Result<(), String> {
    open_default(path)
}

pub(crate) fn parent_of(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

pub(crate) fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(windows)]
use winreg::RegKey;
#[cfg(windows)]
use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

/// 常见表格程序在 Windows 上注册的可执行名；友好名优先于注册表里的间接字符串。
#[cfg(windows)]
const KNOWN: &[(&str, &str)] = &[
    ("excel.exe", "Microsoft Excel"),
    ("et.exe", "WPS Office"),
    ("scalc.exe", "LibreOffice Calc"),
    ("soffice.exe", "LibreOffice"),
    ("planmaker.exe", "SoftMaker PlanMaker"),
    ("gnumeric.exe", "Gnumeric"),
];

#[cfg(windows)]
fn scan(path: &Path) -> Vec<Opener> {
    let mut out: Vec<Opener> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |exe: String| {
        if !Path::new(&exe).is_file() || is_self(&exe) {
            return;
        }
        if !seen.insert(exe.to_lowercase()) {
            return;
        }
        let name = display_name(&exe);
        out.push(Opener { name, exe });
    };
    for (exe, _) in KNOWN {
        if let Some(found) = app_path(exe) {
            add(found);
        }
    }
    if let Some(extension) = extension_of(path) {
        for progid in progids(&extension) {
            if let Some(exe) = command_of(&progid).as_deref().and_then(program_of) {
                add(exe);
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn scan(_path: &Path) -> Vec<Opener> {
    Vec::new()
}

#[cfg(windows)]
fn app_path(exe: &str) -> Option<String> {
    let suffix = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    let redirected =
        format!(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    for (hive, subkey) in [
        (HKEY_CURRENT_USER, suffix.clone()),
        (HKEY_LOCAL_MACHINE, suffix),
        (HKEY_LOCAL_MACHINE, redirected),
    ] {
        let Ok(key) = RegKey::predef(hive).open_subkey(subkey) else {
            continue;
        };
        if let Ok(value) = key.get_value::<String, _>("") {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

#[cfg(windows)]
fn progids(extension: &str) -> Vec<String> {
    let Ok(hkcr) = RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(extension) else {
        return Vec::new();
    };
    let mut found: Vec<String> = Vec::new();
    if let Ok(default) = hkcr.get_value::<String, _>("") {
        push_unique(&mut found, default);
    }
    if let Ok(list) = hkcr.open_subkey("OpenWithProgids") {
        for (name, _) in list.enum_values().flatten() {
            push_unique(&mut found, name);
        }
    }
    found
}

#[cfg(windows)]
fn push_unique(list: &mut Vec<String>, value: String) {
    let value = value.trim();
    if !value.is_empty() && !list.iter().any(|one| one.eq_ignore_ascii_case(value)) {
        list.push(value.to_owned());
    }
}

#[cfg(windows)]
fn command_of(progid: &str) -> Option<String> {
    RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey(format!(r"{progid}\shell\open\command"))
        .ok()?
        .get_value::<String, _>("")
        .ok()
}

/// 从 shell 打开命令里取绝对路径的可执行文件（与 SheetLens `program_of` 相同）。
pub fn program_of(command: &str) -> Option<String> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => command.split_whitespace().next()?,
    };
    Path::new(program).is_absolute().then(|| program.to_owned())
}

#[cfg(windows)]
fn display_name(exe: &str) -> String {
    let file = Path::new(exe)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(exe);
    if let Some((_, name)) = KNOWN
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(file))
    {
        return (*name).to_owned();
    }
    if let Ok(key) = RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(format!(r"Applications\{file}"))
        && let Ok(friendly) = key.get_value::<String, _>("FriendlyAppName")
    {
        let friendly = friendly.trim();
        if !friendly.is_empty() && !friendly.starts_with('@') {
            return friendly.to_owned();
        }
    }
    Path::new(file)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file)
        .to_owned()
}

#[cfg(windows)]
fn is_self(exe: &str) -> bool {
    std::env::current_exe()
        .map(|me| me.to_string_lossy().eq_ignore_ascii_case(exe))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::program_of;

    #[test]
    fn program_of_reads_quoted_and_bare_absolute_paths() {
        assert_eq!(
            program_of("\"C:\\Program Files\\Office\\EXCEL.EXE\" /e \"%1\""),
            Some("C:\\Program Files\\Office\\EXCEL.EXE".to_owned())
        );
        assert_eq!(
            program_of("C:\\Tools\\calc.exe %1"),
            Some("C:\\Tools\\calc.exe".to_owned())
        );
        assert_eq!(program_of("rundll32.exe shell32.dll"), None);
    }
}

/// 枚举本机已安装字体族（Windows 读注册表 Fonts 键，失败返回空列表，由界面退回内置候选）。
pub fn list_fonts() -> Vec<String> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let Ok(key) = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts")
        else {
            return Vec::new();
        };
        let mut names: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (value_name, _) in key.enum_values().flatten() {
            let mut name = value_name.as_str();
            // 去掉 " (TrueType)" / " (OpenType)" / " (All res)" 之类的值名后缀。
            for suffix in [
                " (TrueType)",
                " (OpenType)",
                " (All res)",
                " (VGA res)",
                " (PostScript)",
                " (Bitmap)",
            ] {
                if let Some(rest) = name.strip_suffix(suffix) {
                    name = rest;
                    break;
                }
            }
            // 一个注册表值可能用 " & " 合并多个字体族（例如
            // "Microsoft YaHei & Microsoft YaHei UI"、"Yu Gothic Bold & Yu Gothic UI Semibold & Yu Gothic UI Bold"），
            // 逐段拆开后再剥掉各自末尾的字重/字形后缀。
            for part in name.split('&') {
                let mut owned = part.trim().to_owned();
                loop {
                    let trimmed = owned.trim();
                    let lower = trimmed.to_lowercase();
                    let mut stripped = None;
                    for suffix in [
                        " bold italic",
                        " bold oblique",
                        " bold",
                        " italic",
                        " oblique",
                        " regular",
                        " light",
                        " semibold",
                        " semilight",
                        " extralight",
                        " demibold",
                        " medium",
                        " heavy",
                        " black",
                        " thin",
                        " condensed",
                        " narrow",
                        " ms",
                    ] {
                        if lower.ends_with(suffix) {
                            stripped =
                                Some(trimmed[..trimmed.len() - suffix.len()].trim().to_owned());
                            break;
                        }
                    }
                    match stripped {
                        Some(next) if !next.is_empty() => owned = next,
                        _ => break,
                    }
                }
                let family = owned.trim();
                if family.is_empty()
                    || family.starts_with('@')
                    || family.starts_with('.')
                    || family.starts_with('#')
                {
                    continue;
                }
                if seen.insert(family.to_lowercase()) {
                    names.push(family.to_owned());
                }
            }
        }
        names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        names
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}
