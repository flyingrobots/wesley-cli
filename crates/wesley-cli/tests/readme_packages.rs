//! README accuracy tests: the crate-name note and the package list must match
//! the workspace (`flyingrobots/wesley-cli#18`).

use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

/// Package names of the workspace members, read from each member's manifest.
fn workspace_packages() -> Vec<String> {
    let root = workspace_root();
    let manifest = read(&root.join("Cargo.toml"));
    manifest
        .lines()
        .map(str::trim)
        .filter_map(|line| line.strip_prefix("\"crates/"))
        .filter_map(|line| line.strip_suffix("\","))
        .map(|dir| {
            let member = read(&root.join("crates").join(dir).join("Cargo.toml"));
            member
                .lines()
                .find_map(|line| line.strip_prefix("name = \""))
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or_else(|| panic!("crates/{dir}/Cargo.toml has no package name"))
                .to_owned()
        })
        .collect()
}

fn readme() -> String {
    read(&workspace_root().join("README.md"))
}

/// The lines of the README's first `> [!IMPORTANT]` alert, joined.
fn important_alert(readme: &str) -> String {
    readme
        .lines()
        .skip_while(|line| line.trim() != "> [!IMPORTANT]")
        .skip(1)
        .take_while(|line| line.starts_with('>'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `- `-prefixed lines of the README's `## Packages` section.
fn package_list(readme: &str) -> Vec<String> {
    readme
        .lines()
        .skip_while(|line| line.trim() != "## Packages")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with("- "))
        .map(str::to_owned)
        .collect()
}

#[test]
fn workspace_has_the_expected_members() {
    let packages = workspace_packages();
    assert!(
        packages.iter().any(|name| name == "wesley-cli"),
        "workspace packages: {packages:?}"
    );
    assert!(packages.len() > 1, "workspace packages: {packages:?}");
}

#[test]
fn package_list_names_every_workspace_package() {
    let list = package_list(&readme());
    for package in workspace_packages() {
        let entry = format!("- `{package}`:");
        assert!(
            list.iter().any(|line| line.starts_with(&entry)),
            "README `## Packages` has no `{entry}` entry; list: {list:#?}"
        );
    }
}

#[test]
fn important_alert_names_every_implementation_package() {
    let alert = important_alert(&readme());
    assert!(!alert.is_empty(), "README has no `> [!IMPORTANT]` alert");
    for package in workspace_packages()
        .iter()
        .filter(|name| name.as_str() != "wesley-cli")
    {
        assert!(
            alert.contains(&format!("`{package}`")),
            "README crate-name alert does not name `{package}`: {alert}"
        );
    }
}

#[test]
fn wesley_cli_package_entry_does_not_claim_lowering() {
    let list = package_list(&readme());
    let entry = list
        .iter()
        .find(|line| line.starts_with("- `wesley-cli`:"))
        .unwrap_or_else(|| panic!("README `## Packages` has no `wesley-cli` entry"));
    assert!(
        !entry.to_lowercase().contains("lowering"),
        "`wesley-cli` exports only the format and profile identifiers; lowering lives in `wesley-cli-lowering`: {entry}"
    );
}
