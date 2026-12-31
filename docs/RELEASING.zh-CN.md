# 发版步骤

[English](../RELEASING.md) | **简体中文**

Peekpad 以 Windows 便携可执行文件发布。Release 发布在 GitHub 上；应用的更新检查读取该仓库的 Releases 列表（`crates/peekpad/src/update.rs` 的 `RELEASES_API`，`wangjianguo0405/peekpad`），并在设置页展示每个版本的发布记录。

仓库目前没有 CI 与签名流程，发版是手工步骤。

## 发布一个版本

**1. 版本号只改一处。** workspace 版本在根 `Cargo.toml` 的 `[workspace.package]`，各 crate 通过 `version.workspace = true` 继承。`Cargo.lock` 记录了各 crate 自己的版本，改完版本后跑一次任意 cargo 命令让锁文件更新，不要手改。

**2. 三份更新日志各加一节** —— `CHANGELOG.md`、`docs/CHANGELOG.zh-CN.md`、`docs/CHANGELOG.ja.md`。每个版本一节，按 **Added** / **Improved** / **Fixed** 分组（某组没有内容就省略）。写给要安装它的人看，而不是写给写代码的人看：英文那一节会成为 GitHub Release 说明，也是应用“设置 → 更新管理”里展示的内容。

**3. 构建与验证。**

```bash
cargo test --workspace
cargo build -p peekpad --release
```

可执行文件是 `target/release/peekpad.exe`。与 `README.md`、`CHANGELOG.md` 及 `docs/` 目录一起打成 zip，让压缩包离线也能自我说明。

**4. 提交、打标签、推送、发布。**

```bash
git add Cargo.toml Cargo.lock CHANGELOG.md docs/CHANGELOG*.md
git commit -m "chore: release 0.1.0"
git tag v0.1.0
git push origin main && git push origin v0.1.0
```

然后为该标签创建 GitHub Release，正文粘贴英文更新日志那一节，并附上 zip。

## 压缩包里带什么

`peekpad.exe`、`README.md`、`CHANGELOG.md` 以及 `docs/` 下的译文文档。

## 仓库外还需要什么

- 一个应用能查询 Releases 的 GitHub 仓库（检查通过系统 `curl` 访问公开 API，离线时在设置页显示错误）。
- 目前只做更新检查与发布记录展示，下载与原地安装尚未实现：下载按钮打开 Releases 页面，由使用者手动替换可执行文件。
