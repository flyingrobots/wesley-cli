//! Directive parsing and placement validation for `cli/v1` lowering.

use crate::LoweringError;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use wesley_cli_canon::{ResultSpec, ToolSpec};
use wesley_ir::{DirectiveDefinition, DirectiveLocation, TypeDefinition, TypeKind, WesleyIR};

const CLI_DIRECTIVES: [&str; 6] = [
    "cliTool",
    "cliCommand",
    "pos",
    "flag",
    "exclusive",
    "cliResult",
];

pub(crate) struct ParsedCliCommand {
    pub(crate) id: String,
    pub(crate) intent: String,
    pub(crate) idempotent: bool,
    pub(crate) network: bool,
    pub(crate) emits: Vec<String>,
}

pub(crate) fn validate_directive_definitions(
    defs: &[DirectiveDefinition],
) -> Result<(), LoweringError> {
    for def in defs {
        let expected_location = match def.name.as_str() {
            "cliTool" => DirectiveLocation::Schema,
            "cliCommand" => DirectiveLocation::InputObject,
            "pos" | "flag" | "exclusive" => DirectiveLocation::InputFieldDefinition,
            "cliResult" => DirectiveLocation::Object,
            _ => continue,
        };
        if def.repeatable {
            return Err(LoweringError::InvalidDirectiveDefinition {
                directive: def.name.clone(),
                detail: "directive must not be repeatable in cli/v1".to_owned(),
            });
        }
        if def.locations != [expected_location] {
            return Err(LoweringError::InvalidDirectiveDefinition {
                directive: def.name.clone(),
                detail: format!("expected location {}", expected_location.as_str()),
            });
        }
    }
    Ok(())
}

pub(crate) fn parse_cli_tool(ir: &WesleyIR) -> Result<ToolSpec, LoweringError> {
    let schema_directives = &ir.schema_directives;
    for key in schema_directives.keys() {
        if key != "cliTool" {
            return Err(LoweringError::UnknownDirective {
                directive: key.clone(),
                site: "schema".to_owned(),
            });
        }
    }
    let Some(raw) = schema_directives.get("cliTool") else {
        return Err(LoweringError::MissingCliTool);
    };
    let obj = expect_object(raw, "cliTool", "schema")?;
    reject_unknown_args(obj, &["name", "version", "intent"], "cliTool", "schema")?;

    Ok(ToolSpec {
        name: required_string(obj, "name", "cliTool", "schema")?,
        version: required_string(obj, "version", "cliTool", "schema")?,
        intent: required_string(obj, "intent", "cliTool", "schema")?,
        // WesleyIR does not currently carry schema-level descriptions (RFC 0001 §2.3).
        description: None,
    })
}

pub(crate) fn parse_cli_command(ty: &TypeDefinition) -> Result<ParsedCliCommand, LoweringError> {
    let site = format!("type `{}`", ty.name);
    for key in ty.directives.keys() {
        if key != "cliCommand" {
            return Err(LoweringError::UnknownDirective {
                directive: key.clone(),
                site,
            });
        }
    }
    let raw =
        ty.directives
            .get("cliCommand")
            .ok_or_else(|| LoweringError::InvalidDirectiveTarget {
                directive: "cliCommand".to_owned(),
                site: site.clone(),
                detail: "missing @cliCommand directive".to_owned(),
            })?;
    let obj = expect_object(raw, "cliCommand", &site)?;
    reject_unknown_args(
        obj,
        &["name", "intent", "idempotent", "network", "emits"],
        "cliCommand",
        &site,
    )?;

    let emits = match obj.get("emits") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str().map(ToOwned::to_owned).ok_or_else(|| {
                    LoweringError::InvalidDirectiveArgument {
                        directive: "cliCommand".to_owned(),
                        site: site.clone(),
                        detail: "`emits` entries must be strings".to_owned(),
                    }
                })
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => {
            return Err(LoweringError::InvalidDirectiveArgument {
                directive: "cliCommand".to_owned(),
                site,
                detail: "`emits` must be a list of strings".to_owned(),
            });
        }
    };

    Ok(ParsedCliCommand {
        id: required_string(obj, "name", "cliCommand", &site)?,
        intent: required_string(obj, "intent", "cliCommand", &site)?,
        idempotent: required_bool(obj, "idempotent", "cliCommand", &site)?,
        network: required_bool(obj, "network", "cliCommand", &site)?,
        emits,
    })
}

pub(crate) fn parse_cli_result(ty: &TypeDefinition) -> Result<ResultSpec, LoweringError> {
    let site = format!("type `{}`", ty.name);
    if ty.directives.contains_key("parley_vous_message") {
        return Err(LoweringError::InvalidDirectiveTarget {
            directive: "cliResult".to_owned(),
            site,
            detail: "type cannot carry both @cliResult and @parley_vous_message".to_owned(),
        });
    }
    for key in ty.directives.keys() {
        if key != "cliResult" {
            return Err(LoweringError::UnknownDirective {
                directive: key.clone(),
                site,
            });
        }
    }
    let raw =
        ty.directives
            .get("cliResult")
            .ok_or_else(|| LoweringError::InvalidDirectiveTarget {
                directive: "cliResult".to_owned(),
                site: site.clone(),
                detail: "missing @cliResult directive".to_owned(),
            })?;
    let obj = expect_object(raw, "cliResult", &site)?;
    reject_unknown_args(obj, &["id", "version"], "cliResult", &site)?;

    Ok(ResultSpec {
        id: required_string(obj, "id", "cliResult", &site)?,
        version: required_string(obj, "version", "cliResult", &site)?,
        root_type: ty.name.clone(),
    })
}

pub(crate) fn parse_parley_vous_message(ty: &TypeDefinition) -> Result<ResultSpec, LoweringError> {
    let site = format!("type `{}`", ty.name);
    if ty.directives.contains_key("cliResult") {
        return Err(LoweringError::InvalidDirectiveTarget {
            directive: "parley_vous_message".to_owned(),
            site,
            detail: "type cannot carry both @cliResult and @parley_vous_message".to_owned(),
        });
    }
    for key in ty.directives.keys() {
        if CLI_DIRECTIVES.contains(&key.as_str()) {
            return Err(LoweringError::InvalidDirectiveTarget {
                directive: key.clone(),
                site,
                detail: format!("@{key} is not valid on @parley_vous_message `{}`", ty.name),
            });
        }
    }
    let raw = ty.directives.get("parley_vous_message").ok_or_else(|| {
        LoweringError::InvalidDirectiveTarget {
            directive: "parley_vous_message".to_owned(),
            site: site.clone(),
            detail: "missing @parley_vous_message directive".to_owned(),
        }
    })?;
    let obj = expect_object(raw, "parley_vous_message", &site)?;

    Ok(ResultSpec {
        id: required_string(obj, "id", "parley_vous_message", &site)?,
        version: required_string(obj, "version", "parley_vous_message", &site)?,
        root_type: ty.name.clone(),
    })
}

pub(crate) fn parse_pos(site: &str, raw: &Value) -> Result<(u32, bool), LoweringError> {
    let obj = expect_object(raw, "pos", site)?;
    reject_unknown_args(obj, &["index", "rest"], "pos", site)?;

    let index_val = obj
        .get("index")
        .ok_or_else(|| LoweringError::InvalidDirectiveArgument {
            directive: "pos".to_owned(),
            site: site.to_owned(),
            detail: "missing required `index` integer".to_owned(),
        })?;
    let index_i64 = index_val
        .as_i64()
        .ok_or_else(|| LoweringError::InvalidDirectiveArgument {
            directive: "pos".to_owned(),
            site: site.to_owned(),
            detail: "`index` must be an integer".to_owned(),
        })?;
    let index = u32::try_from(index_i64).map_err(|_| LoweringError::InvalidDirectiveArgument {
        directive: "pos".to_owned(),
        site: site.to_owned(),
        detail: "`index` must be a non-negative 32-bit integer".to_owned(),
    })?;

    let rest = match obj.get("rest") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(LoweringError::InvalidDirectiveArgument {
                directive: "pos".to_owned(),
                site: site.to_owned(),
                detail: "`rest` must be a boolean".to_owned(),
            });
        }
    };

    Ok((index, rest))
}

pub(crate) fn parse_flag(
    site: &str,
    raw: &Value,
) -> Result<(String, Option<String>), LoweringError> {
    let obj = expect_object(raw, "flag", site)?;
    reject_unknown_args(obj, &["name", "short"], "flag", site)?;

    let long = required_string(obj, "name", "flag", site)?;
    let short = match obj.get("short") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            return Err(LoweringError::InvalidDirectiveArgument {
                directive: "flag".to_owned(),
                site: site.to_owned(),
                detail: "`short` must be a string".to_owned(),
            });
        }
    };
    Ok((long, short))
}

pub(crate) fn parse_exclusive(site: &str, raw: &Value) -> Result<String, LoweringError> {
    let obj = expect_object(raw, "exclusive", site)?;
    reject_unknown_args(obj, &["group"], "exclusive", site)?;
    required_string(obj, "group", "exclusive", site)
}

pub(crate) fn check_non_cli_type_directives(ty: &TypeDefinition) -> Result<(), LoweringError> {
    let type_site = format!("type `{}`", ty.name);
    for key in ty.directives.keys() {
        if key == "cliCommand" && ty.kind != TypeKind::InputObject {
            return Err(LoweringError::InvalidDirectiveTarget {
                directive: key.clone(),
                site: type_site,
                detail: "@cliCommand is only valid on INPUT_OBJECT".to_owned(),
            });
        }
        if key == "cliResult" && ty.kind != TypeKind::Object {
            return Err(LoweringError::InvalidDirectiveTarget {
                directive: key.clone(),
                site: type_site,
                detail: "@cliResult is only valid on OBJECT".to_owned(),
            });
        }
        if CLI_DIRECTIVES.contains(&key.as_str()) {
            return Err(LoweringError::InvalidDirectiveTarget {
                directive: key.clone(),
                site: type_site,
                detail: format!("@{key} is not valid on {:?} `{}`", ty.kind, ty.name),
            });
        }
    }
    for field in &ty.fields {
        let field_site = format!("field `{}.{}`", ty.name, field.name);
        for key in field.directives.keys() {
            if CLI_DIRECTIVES.contains(&key.as_str()) {
                return Err(LoweringError::InvalidDirectiveTarget {
                    directive: key.clone(),
                    site: field_site,
                    detail: format!("@{key} is only valid on @cliCommand input fields"),
                });
            }
        }
    }
    Ok(())
}

fn expect_object<'a>(
    raw: &'a Value,
    directive: &str,
    site: &str,
) -> Result<&'a Map<String, Value>, LoweringError> {
    raw.as_object()
        .ok_or_else(|| LoweringError::InvalidDirectiveArgument {
            directive: directive.to_owned(),
            site: site.to_owned(),
            detail: "directive must be applied once with an argument map".to_owned(),
        })
}

fn reject_unknown_args(
    obj: &Map<String, Value>,
    allowed: &[&str],
    directive: &str,
    site: &str,
) -> Result<(), LoweringError> {
    let allowed_set: BTreeSet<&str> = allowed.iter().copied().collect();
    for key in obj.keys() {
        if !allowed_set.contains(key.as_str()) {
            return Err(LoweringError::InvalidDirectiveArgument {
                directive: directive.to_owned(),
                site: site.to_owned(),
                detail: format!("unknown argument `{key}`"),
            });
        }
    }
    Ok(())
}

fn required_string(
    obj: &Map<String, Value>,
    key: &str,
    directive: &str,
    site: &str,
) -> Result<String, LoweringError> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| LoweringError::InvalidDirectiveArgument {
            directive: directive.to_owned(),
            site: site.to_owned(),
            detail: format!("missing or non-string `{key}`"),
        })
}

fn required_bool(
    obj: &Map<String, Value>,
    key: &str,
    directive: &str,
    site: &str,
) -> Result<bool, LoweringError> {
    obj.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| LoweringError::InvalidDirectiveArgument {
            directive: directive.to_owned(),
            site: site.to_owned(),
            detail: format!("missing or non-boolean `{key}`"),
        })
}
