//! 界面层按职责分类：
//! - `panels`：功能区、文件/工作表标签、工作表侧栏、公式栏、状态栏、查找面板
//! - `pages`：首页（欢迎页）
//! - `menus`：通用右键菜单、网格菜单、迷你工具栏、工作表菜单、调色板
//! - `dialogs`：设置、定位、筛选弹层、列表验证下拉
//! - 根目录：图标、文本输入框、系统外壳动作

pub mod clipboard;
pub mod dialogs;
pub mod ghost;
pub mod icons;
pub mod menus;
pub mod pages;
pub mod panels;
pub mod shell;
pub mod text_field;
pub mod tooltip;
