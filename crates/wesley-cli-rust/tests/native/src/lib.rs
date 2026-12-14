//! Native declarations generated from the same input as the standalone test.
#![forbid(unsafe_code)]

pub mod commands {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

#[cfg(test)]
mod tests {
    use super::commands::{lifecycle, lookup, parse, summary};
    use parley_vous::bridge::{DeclaredType, ToolDeclaration};
    use serde_json::{Value, json};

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
        let (command, _) = parse(&["check".into()]).unwrap();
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
        use super::commands::{
            CheckArgs, CliAction, CliArgs, CommandPolicy, PreparedRun, prepare_run,
            strip_writer_flags, tool_declaration,
        };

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
}
