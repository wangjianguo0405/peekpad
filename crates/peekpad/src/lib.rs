//! peekpad 的界面与状态：`main.rs` 只负责启动窗口，其余都在这个库 crate 里，
//! 这样集成测试可以直接用 GPUI 的无头测试环境驱动它。

pub mod app;
pub mod home;
pub mod i18n;
pub mod native;
pub mod remote_media;
pub mod store;
pub mod theme;
pub mod ui;
pub mod update;
pub mod views;
