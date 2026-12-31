# Releasing

**English** | [简体中文](docs/RELEASING.zh-CN.md)

Peekpad ships as a portable Windows executable. Releases are published on GitHub;
the app's update check reads the repository's Releases list
(`RELEASES_API` in `crates/peekpad/src/update.rs`,
`wangjianguo0405/peekpad`) and shows each release's notes in Settings.

There is no CI or signing pipeline in the repository yet — a release is cut by
hand.

## Cutting a version

**1. The version, in one place.** The workspace version lives in the root
`Cargo.toml` under `[workspace.package]`; every crate inherits it through
`version.workspace = true`. `Cargo.lock` records the crates' own versions, so
run any cargo command after bumping instead of editing the lock by hand.

**2. A section in each of the three changelogs** — `CHANGELOG.md`,
`docs/CHANGELOG.zh-CN.md`, `docs/CHANGELOG.ja.md`. One section per release,
grouped into **Added** / **Improved** / **Fixed** (leave out a group that has
nothing to say). Write for whoever is asked to install it, not for whoever
wrote the code: the English section becomes the GitHub release notes and what
the app shows in Settings → Update management.

**3. Build and verify.**

```bash
cargo test --workspace
cargo build -p peekpad --release
```

The executable is `target/release/peekpad.exe`. Package it as a zip together
with `README.md`, `CHANGELOG.md` and the `docs/` folder so the archive explains
itself offline.

**4. Commit, tag, push, publish.**

```bash
git add Cargo.toml Cargo.lock CHANGELOG.md docs/CHANGELOG*.md
git commit -m "chore: release 0.1.0"
git tag v0.1.0
git push origin main && git push origin v0.1.0
```

Then create a GitHub Release for the tag, paste the English changelog section
as the release body, and attach the zip.

## What the archive carries

`peekpad.exe`, `README.md`, `CHANGELOG.md` and the translated docs under
`docs/`.

## What a release needs that is not in the repo

- A GitHub repository whose Releases the app can query (the check uses the
  system `curl` against the public API and falls back to an error in Settings
  when offline).
- The app checks for updates and shows release notes; downloading and
  installing in place are not implemented yet, so the download action opens
  the Releases page and the reader replaces the executable by hand.
