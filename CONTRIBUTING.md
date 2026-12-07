# Contributing

1. Check the open frontier with `taskalisk plan --human` or open issues.
2. File new tasks using `.github/ISSUE_TEMPLATE/` (`issue-dag/2` frontmatter).
3. Open a draft pull request referencing the issue (`Closes ...` or `Refs ...`), demonstrate RED tests first, then implement until GREEN.
4. Run `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` before undrafting.
