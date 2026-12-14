//! Native declarations generated from the same input as the standalone test.
#![forbid(unsafe_code)]

pub mod commands {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

pub mod rich_commands {
    include!(concat!(env!("OUT_DIR"), "/rich_bindings.rs"));
}

#[allow(dead_code, non_camel_case_types)]
pub mod rich_standalone {
    include!(concat!(env!("OUT_DIR"), "/rich_standalone_bindings.rs"));
}

#[allow(dead_code, non_camel_case_types)]
pub mod gh_wait {
    include!("../../../../../examples/gh-wait/rust/cli.rs");
}

#[cfg(test)]
mod tests {
    use super::commands::{
        CheckArgs, CliAction, CliArgs, CommandPolicy, PreparedRun, lifecycle, lookup, parse,
        prepare_run, strip_writer_flags, summary, tool_declaration,
    };
    use super::rich_commands;
    use parley_vous::Adapter;
    use parley_vous::bridge::{DeclaredType, EmitRequest, RUN_DISCOVERED, Route, ToolDeclaration};
    use serde_json::{Value, json};
    use std::path::Path;
    use std::process::Command;

    fn schema(id: &str) -> Value {
        json!({"properties":{"_schema":{"const":{"id":id,"version":"2.0.1"}}}})
    }

    fn record(id: &str) -> DeclaredType {
        DeclaredType {
            id: id.to_owned(),
            version: "2.0.1".to_owned(),
            schema: Some(serde_json::from_value(schema(id)).unwrap()),
        }
    }

    #[test]
    fn native_result_belongs_to_the_resolved_command() {
        let CliAction::Command(args) = parse(&["check".into()]).unwrap() else {
            panic!("expected command action");
        };
        let command = lookup(args.command_id()).unwrap();
        let tool: ToolDeclaration = command
            .declaration(&["stdin"], &["report"], lifecycle(), |result| {
                Some(schema(result.id))
            })
            .unwrap();
        assert_eq!(
            (tool.tool.as_str(), tool.version.as_str()),
            ("sample", "1.2.3")
        );
        let [check] = tool.commands.as_slice() else {
            panic!("one command expected")
        };
        assert_eq!(check.name, "check");
        assert_eq!(check.intent, "Check a record");
        assert_eq!(check.effects.reads, ["stdin"]);
        assert_eq!(check.effects.writes, ["report"]);
        assert!(!check.effects.network && !check.effects.idempotent);
        assert_eq!(check.emits.len(), 4);
        assert_eq!(check.emits.last(), Some(&record("sample.check")));
    }

    #[test]
    fn a_private_summary_cannot_claim_another_commands_result() {
        let view = lookup("view").unwrap();
        assert!(
            view.declaration(&[], &[], summary(record("sample.check")), |_| None)
                .is_none()
        );
    }

    #[test]
    fn a_resultless_command_can_supply_its_own_summary() {
        let view = lookup("view").unwrap();
        let tool = view
            .declaration(&[], &[], summary(record("sample.summary")), |_| None)
            .unwrap();
        assert_eq!(tool.commands[0].emits, [record("sample.summary")]);
    }

    #[test]
    fn mismatched_schema_identity_declines_the_binding() {
        let check = lookup("check").unwrap();
        assert!(
            check
                .declaration(&[], &[], lifecycle(), |_| Some(schema("sample.other")))
                .is_none()
        );
    }

    #[test]
    fn resolved_json_and_command_policy_with_secrets_and_retention() {
        let stripped = strip_writer_flags(&[
            "--human".into(),
            "--dry-run".into(),
            "check".into(),
            "--".into(),
            "--schema".into(),
        ]);
        assert!(stripped.flags.human);
        assert!(stripped.flags.dry_run);
        assert!(!stripped.flags.schema);
        assert_eq!(stripped.argv, vec!["check", "--", "--schema"]);

        let action = parse(&["check".into()]).unwrap();
        assert_eq!(action, CliAction::Command(CliArgs::Check(CheckArgs {})));
        let CliAction::Command(cli_args) = action else {
            panic!("expected command");
        };
        let resolved = cli_args.to_resolved_json();
        assert_eq!(resolved.get("command"), Some(&json!("check")));
        assert_eq!(resolved.get("args"), Some(&json!({})));

        let tool = tool_declaration(
            Some(100),
            |cmd| CommandPolicy {
                reads: if cmd.id == "check" {
                    &["stdin"][..]
                } else {
                    &[]
                },
                writes: if cmd.id == "check" {
                    &["report"][..]
                } else {
                    &[]
                },
                secrets: &["GH_TOKEN", "GITHUB_TOKEN"],
                errors: None,
                records: lifecycle(),
            },
            |result| Some(schema(result.id)),
        )
        .unwrap();
        assert_eq!(tool.retention.as_ref().map(|r| r.count), Some(100));
        assert_eq!(tool.commands.len(), 2);
        assert_eq!(tool.commands[0].secrets, ["GH_TOKEN", "GITHUB_TOKEN"]);

        // Non-positive retention is rejected.
        assert!(
            tool_declaration(
                Some(0),
                |_| CommandPolicy::default(),
                |result| Some(schema(result.id)),
            )
            .is_none()
        );

        let prepared = prepare_run(&["--human".into(), "check".into()]);
        match prepared {
            PreparedRun::Invoke {
                command,
                args,
                config,
            } => {
                assert_eq!(command.id, "check");
                assert_eq!(args, CliArgs::Check(CheckArgs {}));
                assert_eq!(config.argv, vec!["--human", "check"]);
                assert_eq!(config.resolved, Some(resolved));
            }
            other => panic!("expected PreparedRun::Invoke, got {other:?}"),
        }
    }

    #[test]
    fn rich_multiword_network_contract_resolved_json_and_policy() {
        // Base parse_cli remains 100% RFC 0001 cli/v1 conformant and rejects undeclared --dry-run.
        let base_err = rich_commands::parse_cli(&[
            "pr".into(),
            "wait".into(),
            "--dry-run".into(),
            "42".into(),
        ])
        .unwrap_err();
        assert_eq!(base_err.diagnostic.code(), "cli.unknown_option");

        let prepared = rich_commands::prepare_run(&[
            "--dry-run".into(),
            "pr".into(),
            "wait".into(),
            "42".into(),
            "--interval=5".into(),
            "-m".into(),
            "ALL".into(),
            "--".into(),
            "--human".into(),
            "ci/test".into(),
        ]);
        let rich_commands::PreparedRun::Invoke {
            command,
            args,
            config,
        } = prepared
        else {
            panic!("expected PreparedRun::Invoke");
        };
        assert_eq!(command.id, "pr.wait");
        assert!(command.network && command.idempotent);
        assert_eq!(
            config.argv,
            vec![
                "--dry-run",
                "pr.wait",
                "42",
                "--interval=5",
                "-m",
                "ALL",
                "--",
                "--human",
                "ci/test"
            ]
        );
        let expected_resolved = json!({
            "command": "pr.wait",
            "args": {
                "pr": 42,
                "checks": ["--human", "ci/test"],
                "mode": "ALL",
                "interval": 5
            }
        });
        assert_eq!(Value::Object(config.resolved.unwrap()), expected_resolved);
        assert_eq!(
            args,
            rich_commands::CliArgs::PrWait(rich_commands::PrWaitArgs {
                pr: 42,
                checks: Some(vec!["--human".into(), "ci/test".into()]),
                repo: None,
                mode: rich_commands::WaitMode::All,
                interval: 5,
            })
        );

        // Multi-command ToolDeclaration with secrets, retention, and wrapped canonical schema.
        let tool = rich_commands::tool_declaration(
            Some(100),
            |_cmd| rich_commands::CommandPolicy {
                reads: &["github.api"],
                writes: &[],
                secrets: &["GH_TOKEN", "GITHUB_TOKEN"],
                errors: None,
                records: rich_commands::lifecycle(),
            },
            rich_commands::parley_vous_result_schema,
        )
        .unwrap();
        assert_eq!(tool.tool, "gh-wait");
        assert_eq!(tool.version, "0.3.0");
        assert_eq!(tool.retention.as_ref().map(|r| r.count), Some(100));
        assert_eq!(tool.commands.len(), 2);
        assert_eq!(tool.commands[0].name, "pr.wait");
        assert!(tool.commands[0].effects.network);
        assert_eq!(tool.commands[0].secrets, ["GH_TOKEN", "GITHUB_TOKEN"]);
        assert_eq!(tool.commands[1].name, "run.wait");
    }

    fn rich_tool_declaration() -> ToolDeclaration {
        rich_commands::tool_declaration(
            Some(100),
            |_cmd| rich_commands::CommandPolicy {
                reads: &["github.api"],
                writes: &[],
                secrets: &["GH_TOKEN", "GITHUB_TOKEN"],
                errors: None,
                records: rich_commands::lifecycle(),
            },
            rich_commands::parley_vous_result_schema,
        )
        .unwrap()
    }

    fn collect_files_recursively(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files_recursively(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    #[test]
    fn run_with_adapter_end_to_end_dispatch_discovery_and_startup_failure() {
        const CASE_ENV: &str = "WESLEY_NATIVE_PARLEY_CASE";
        if let Ok(case) = std::env::var(CASE_ENV) {
            let tool = rich_tool_declaration();
            let mut adapter = Adapter::new().unwrap();
            match case.as_str() {
                "invoke" => {
                    let argv: Vec<String> = vec![
                        "pr".into(),
                        "wait".into(),
                        "42".into(),
                        "--interval=5".into(),
                        "ci/build".into(),
                    ];
                    let mut called = false;
                    let outcome = rich_commands::run_with_adapter(
                        &mut adapter,
                        &tool,
                        &argv,
                        |api, run, cmd, args| {
                            called = true;
                            assert_eq!(cmd.id, "pr.wait");
                            let rich_commands::CliArgs::PrWait(pr_args) = args else {
                                panic!("expected PrWait");
                            };
                            assert_eq!(pr_args.pr, 42);
                            assert_eq!(pr_args.interval, 5);
                            assert_eq!(pr_args.checks, Some(vec!["ci/build".into()]));
                            assert_eq!(pr_args.mode, rich_commands::WaitMode::Required);
                            let record = json!({
                                "event": "result",
                                "passed": true,
                                "_schema": {
                                    "id": rich_commands::WaitResult::RESULT_REF.id,
                                    "version": rich_commands::WaitResult::RESULT_REF.version
                                }
                            });
                            let emit = api.emit(
                                run,
                                &EmitRequest {
                                    record: serde_json::from_value(record).unwrap(),
                                    receipt_extra: None,
                                    route: Route::Stdout,
                                },
                            )?;
                            assert_eq!(emit.outcome.code, parley_vous::bridge::RECORD_WRITTEN);
                            Ok(0)
                        },
                    )
                    .unwrap();
                    assert!(called);
                    assert_eq!(outcome.exit_status(), 0);
                }
                "schema" => {
                    let argv = vec!["--schema".into()];
                    let outcome = rich_commands::run_with_adapter(
                        &mut adapter,
                        &tool,
                        &argv,
                        |_api, _run, _cmd, _args| {
                            panic!("handler must not run during --schema discovery");
                        },
                    )
                    .unwrap();
                    assert_eq!(outcome.exit_status(), 0);
                    let rich_commands::RunOutcome::Handled(handled) = outcome else {
                        panic!("expected Handled");
                    };
                    assert_eq!(handled.start.outcome.code, RUN_DISCOVERED);
                }
                "help" => {
                    let argv = vec!["--help".into()];
                    let outcome = rich_commands::run_with_adapter(
                        &mut adapter,
                        &tool,
                        &argv,
                        |_api, _run, _cmd, _args| {
                            panic!("handler must not run during --help discovery");
                        },
                    )
                    .unwrap();
                    assert_eq!(outcome.exit_status(), 0);
                    let rich_commands::RunOutcome::Handled(handled) = outcome else {
                        panic!("expected Handled");
                    };
                    assert_eq!(handled.start.outcome.code, RUN_DISCOVERED);
                }
                "invalid" => {
                    let argv = vec!["pr".into(), "wait".into(), "--bogus".into()];
                    let outcome = rich_commands::run_with_adapter(
                        &mut adapter,
                        &tool,
                        &argv,
                        |_api, _run, _cmd, _args| {
                            panic!("handler must not run on invalid argv");
                        },
                    )
                    .unwrap();
                    assert_eq!(outcome.exit_status(), 3);
                    let rich_commands::RunOutcome::StartupFailed { error, failure, .. } = outcome
                    else {
                        panic!("expected StartupFailed");
                    };
                    assert_eq!(error.diagnostic.code(), "cli.unknown_option");
                    assert_eq!(failure.schema.id, "parley-vous.startup.failed");
                    assert_eq!(failure.code, "startup.arguments_invalid");
                }
                other => panic!("unexpected case: {other}"),
            }
            return;
        }

        let base =
            std::env::temp_dir().join(format!("wesley-native-parley-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        for case in ["invoke", "schema", "help", "invalid"] {
            let state_dir = base.join(case).join("state");
            let work_dir = base.join(case).join("work");
            std::fs::create_dir_all(&state_dir).unwrap();
            std::fs::create_dir_all(&work_dir).unwrap();

            let output = Command::new(std::env::current_exe().unwrap())
                .current_dir(&work_dir)
                .args([
                    "--exact",
                    "tests::run_with_adapter_end_to_end_dispatch_discovery_and_startup_failure",
                    "--nocapture",
                ])
                .env(CASE_ENV, case)
                .env("XDG_STATE_HOME", &state_dir)
                .env("HOME", &work_dir)
                .output()
                .unwrap();

            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "case {case} failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
            );

            let mut files = Vec::new();
            collect_files_recursively(&base.join(case), &mut files);
            if case == "invalid" {
                let startup_line = stderr
                    .lines()
                    .find(|line| line.contains("\"parley-vous.startup.failed\""))
                    .unwrap_or_else(|| {
                        panic!("expected parley-vous.startup.failed on stderr, got:\n{stderr}")
                    });
                let parsed: Value = serde_json::from_str(startup_line).unwrap();
                assert_eq!(parsed["event"], "startup.failed");
                assert_eq!(parsed["code"], "startup.arguments_invalid");
                assert_eq!(parsed["_schema"]["id"], "parley-vous.startup.failed");
                assert!(
                    files.is_empty(),
                    "startup failure must not create any receipt, found: {files:?}"
                );
            } else if case == "invoke" {
                let receipt_file = files
                    .iter()
                    .find(|p| p.extension().is_some_and(|e| e == "jsonl"))
                    .unwrap_or_else(|| {
                        panic!("successful invocation must write a receipt, found: {files:?}")
                    });
                let contents = std::fs::read_to_string(receipt_file).unwrap();
                let head_line = contents
                    .lines()
                    .find(|line| line.contains("\"receipt.head\""))
                    .unwrap_or_else(|| panic!("expected receipt.head in receipt:\n{contents}"));
                let head: Value = serde_json::from_str(head_line).unwrap();
                assert_eq!(
                    head["resolved"],
                    json!({
                        "command": "pr.wait",
                        "args": {
                            "pr": 42,
                            "checks": ["ci/build"],
                            "mode": "REQUIRED",
                            "interval": 5
                        }
                    })
                );
            }
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn command_policy_errors_validation_accepts_bound_and_rejects_mismatched_schemas() {
        let cmd = rich_commands::lookup("pr.wait").unwrap();

        let core_error = DeclaredType {
            id: "parley-vous.error".to_owned(),
            version: "1.0.0".to_owned(),
            schema: None,
        };
        let mut custom_schema = serde_json::Map::new();
        custom_schema.insert("type".to_owned(), json!("object"));
        custom_schema.insert(
            "properties".to_owned(),
            json!({ "_schema": { "const": { "id": "gh-wait.err", "version": "1.0.0" } } }),
        );
        let bound_custom_error = DeclaredType {
            id: "gh-wait.err".to_owned(),
            version: "1.0.0".to_owned(),
            schema: Some(custom_schema.clone()),
        };

        // Valid: schema-less core error + identity-bound custom error.
        let ok = cmd.declaration_with_policy(
            rich_commands::CommandPolicy {
                reads: &["github.api"],
                writes: &[],
                secrets: &["GH_TOKEN"],
                errors: Some(vec![core_error.clone(), bound_custom_error]),
                records: rich_commands::lifecycle(),
            },
            None,
            rich_commands::parley_vous_result_schema,
        );
        assert!(ok.is_some());

        // Invalid: schema-bearing parley-vous.* core error must fail closed.
        let bad_core_error = DeclaredType {
            id: "parley-vous.error".to_owned(),
            version: "1.0.0".to_owned(),
            schema: Some(custom_schema.clone()),
        };
        assert!(
            cmd.declaration_with_policy(
                rich_commands::CommandPolicy {
                    reads: &[],
                    writes: &[],
                    secrets: &[],
                    errors: Some(vec![bad_core_error]),
                    records: rich_commands::lifecycle(),
                },
                None,
                rich_commands::parley_vous_result_schema,
            )
            .is_none()
        );

        // Invalid: custom error with missing schema must fail closed.
        let unbound_custom_error = DeclaredType {
            id: "gh-wait.err".to_owned(),
            version: "1.0.0".to_owned(),
            schema: None,
        };
        assert!(
            cmd.declaration_with_policy(
                rich_commands::CommandPolicy {
                    reads: &[],
                    writes: &[],
                    secrets: &[],
                    errors: Some(vec![unbound_custom_error]),
                    records: rich_commands::lifecycle(),
                },
                None,
                rich_commands::parley_vous_result_schema,
            )
            .is_none()
        );
    }
}
