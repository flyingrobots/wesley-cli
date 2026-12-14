//! Proves that enabling `Target::ParleyVous` leaves base `parse_cli` verdicts
//! identical to `Target::Standalone` across valid commands, controls, and diagnostics.
#![forbid(unsafe_code)]

use native_binding_test::rich_commands as pv;
use native_binding_test::rich_standalone as standalone;

fn argv(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(|token| (*token).to_owned()).collect()
}

fn assert_wait_mode_eq(actual: &pv::WaitMode, expected: &standalone::WaitMode, case: &[&str]) {
    let matches = matches!(
        (actual, expected),
        (pv::WaitMode::All, standalone::WaitMode::All)
            | (pv::WaitMode::Required, standalone::WaitMode::Required)
    );
    assert!(
        matches,
        "WaitMode diverged for {case:?}: parley_vous={actual:?}, standalone={expected:?}"
    );
}

fn assert_action_eq(actual: &pv::CliAction, expected: &standalone::CliAction, case: &[&str]) {
    match (actual, expected) {
        (
            pv::CliAction::Help {
                command: pv_cmd,
                text: pv_text,
            },
            standalone::CliAction::Help {
                command: st_cmd,
                text: st_text,
            },
        ) => {
            assert_eq!(pv_cmd, st_cmd, "Help command diverged for {case:?}");
            assert_eq!(pv_text, st_text, "Help text diverged for {case:?}");
        }
        (
            pv::CliAction::Version { version: pv_ver },
            standalone::CliAction::Version { version: st_ver },
        ) => {
            assert_eq!(pv_ver, st_ver, "Version diverged for {case:?}");
        }
        (pv::CliAction::Command(pv_args), standalone::CliAction::Command(st_args)) => {
            assert_eq!(
                pv_args.command_id(),
                st_args.command_id(),
                "command_id diverged for {case:?}"
            );
            match (pv_args, st_args) {
                (pv::CliArgs::PrWait(p), standalone::CliArgs::PrWait(s)) => {
                    assert_eq!(p.pr, s.pr, "pr diverged for {case:?}");
                    assert_eq!(p.checks, s.checks, "checks diverged for {case:?}");
                    assert_eq!(p.repo, s.repo, "repo diverged for {case:?}");
                    assert_wait_mode_eq(&p.mode, &s.mode, case);
                    assert_eq!(p.interval, s.interval, "interval diverged for {case:?}");
                }
                (pv::CliArgs::RunWait(p), standalone::CliArgs::RunWait(s)) => {
                    assert_eq!(p.run_id, s.run_id, "run_id diverged for {case:?}");
                    assert_eq!(p.repo, s.repo, "repo diverged for {case:?}");
                }
                _ => panic!("CliArgs variant diverged for {case:?}"),
            }
        }
        _ => panic!(
            "CliAction variant diverged for {case:?}: parley_vous={actual:?}, standalone={expected:?}"
        ),
    }
}

#[test]
fn parley_vous_parse_cli_matches_standalone_on_valid_commands_and_controls() {
    // Oracle: RFC 0001 §6 parser invariance — Target::ParleyVous must not alter base parse_cli.
    let valid_cases: &[&[&str]] = &[
        &["pr", "wait", "42"],
        &["pr", "wait", "42", "ci/build", "ci/lint"],
        &[
            "pr",
            "wait",
            "42",
            "--repo",
            "flyingrobots/wesley-cli",
            "--mode",
            "ALL",
            "--interval=5",
        ],
        &[
            "pr",
            "wait",
            "42",
            "-R",
            "org/repo",
            "-m",
            "REQUIRED",
            "--interval",
            "-1",
        ],
        &[
            "pr",
            "wait",
            "42",
            "--",
            "--human",
            "--humanize",
            "--dry-run",
            "--schema",
        ],
        &["run", "wait", "999", "-R", "org/repo"],
        &["--help"],
        &["-h"],
        &["pr", "--help"],
        &["pr", "wait", "--help"],
        &["run", "wait", "-h"],
        &["--version"],
    ];

    for case in valid_cases {
        let input = argv(case);
        let pv_action = pv::parse_cli(&input)
            .unwrap_or_else(|err| panic!("parley_vous parse_cli failed for {case:?}: {err:?}"));
        let st_action = standalone::parse_cli(&input)
            .unwrap_or_else(|err| panic!("standalone parse_cli failed for {case:?}: {err:?}"));
        assert_action_eq(&pv_action, &st_action, case);
    }
}

#[test]
fn parley_vous_parse_cli_matches_standalone_on_invalid_argv_diagnostics() {
    // Oracle: RFC 0001 §6 — base parse_cli rejects writer flags and invalid argv identically
    // whether generated with Target::Standalone or Target::ParleyVous.
    let invalid_cases: &[(&[&str], &str)] = &[
        (&[], "cli.missing_command"),
        (&["bogus"], "cli.unknown_command"),
        (&["pr"], "cli.missing_command"),
        (&["pr", "bogus"], "cli.unknown_command"),
        (&["pr", "wait"], "cli.missing_required"),
        (&["pr", "wait", "not-an-int"], "cli.invalid_type"),
        (
            &["pr", "wait", "42", "--interval", "abc"],
            "cli.invalid_type",
        ),
        (
            &["pr", "wait", "42", "--interval", "2147483648"],
            "cli.invalid_type",
        ),
        (
            &["pr", "wait", "42", "--mode", "INVALID"],
            "cli.invalid_type",
        ),
        (&["pr", "wait", "42", "--repo"], "cli.missing_value"),
        (
            &["pr", "wait", "42", "--repo", "a", "--repo", "b"],
            "cli.duplicate_option",
        ),
        (&["pr", "wait", "42", "--unknown"], "cli.unknown_option"),
        (&["--human", "pr", "wait", "42"], "cli.unknown_command"),
        (&["--humanize", "pr", "wait", "42"], "cli.unknown_command"),
        (&["--dry-run", "pr", "wait", "42"], "cli.unknown_command"),
        (&["--schema"], "cli.unknown_command"),
        (&["pr", "wait", "42", "--human"], "cli.unknown_option"),
        (&["pr", "wait", "42", "--humanize"], "cli.unknown_option"),
        (&["pr", "wait", "42", "--dry-run"], "cli.unknown_option"),
        (&["pr", "wait", "42", "--schema"], "cli.unknown_option"),
        (&["run", "wait", "1", "extra"], "cli.unexpected_positional"),
    ];

    for (case, expected_code) in invalid_cases {
        let input = argv(case);
        let pv_err = pv::parse_cli(&input).expect_err(&format!(
            "parley_vous parse_cli unexpectedly succeeded for {case:?}"
        ));
        let st_err = standalone::parse_cli(&input).expect_err(&format!(
            "standalone parse_cli unexpectedly succeeded for {case:?}"
        ));

        assert_eq!(
            pv_err.diagnostic.code(),
            *expected_code,
            "unexpected diagnostic code for {case:?}"
        );
        assert_eq!(
            pv_err.diagnostic.code(),
            st_err.diagnostic.code(),
            "diagnostic code diverged for {case:?}"
        );
        assert_eq!(
            pv_err.message, st_err.message,
            "error message diverged for {case:?}"
        );
        assert_eq!(
            pv_err.usage, st_err.usage,
            "error usage diverged for {case:?}"
        );
    }
}
