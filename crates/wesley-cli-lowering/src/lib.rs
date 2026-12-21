//! Semantic lowering from Wesley L1 IR (`wesley_ir::WesleyIR`) to
//! `wesley.cli.canon/v1` (`wesley_cli_canon::CanonV1`) under `cli/v1`.
//!
//! Implements RFC 0001 §2.2 and §3.

#![forbid(unsafe_code)]

mod directives;
mod error;
mod types;

pub use error::LoweringError;

use directives::{
    ParsedCliCommand, check_non_cli_type_directives, parse_cli_command, parse_cli_result,
    parse_cli_tool, parse_exclusive, parse_flag, parse_parley_vous_message, parse_pos,
    validate_directive_definitions,
};
use std::collections::BTreeMap;
use types::{collect_reachable_types, lower_arg_type, lower_flag_default};
use wesley_cli_canon::{
    CanonV1, CommandSpec, ExclusiveGroupSpec, FORMAT_V1, FlagSpec, PROFILE_V1, PositionalSpec,
    ResultRef, ResultSpec, validate_canon,
};
use wesley_ir::{TypeDefinition, TypeKind, WesleyIR};

/// Lowers a [`WesleyIR`] document into a validated [`CanonV1`] artifact under
/// the `cli/v1` semantic profile.
///
/// # Errors
///
/// Returns [`LoweringError`] if any `cli/v1` admission, directive, type,
/// default, or referential invariant is violated.
///
/// # Panics
///
/// This function does not intentionally panic.
pub fn lower_ir(ir: &WesleyIR) -> Result<CanonV1, LoweringError> {
    validate_directive_definitions(&ir.directive_definitions)?;
    let tool = parse_cli_tool(ir)?;

    let mut type_index: BTreeMap<&str, &TypeDefinition> = BTreeMap::new();
    for ty in &ir.types {
        if type_index.insert(ty.name.as_str(), ty).is_some() {
            return Err(LoweringError::UnsupportedType {
                type_name: ty.name.clone(),
                site: "types".to_owned(),
                detail: "duplicate type definition in L1 IR".to_owned(),
            });
        }
    }

    let mut cli_results_by_type: BTreeMap<String, ResultSpec> = BTreeMap::new();
    let mut parley_messages_by_type: BTreeMap<String, ResultSpec> = BTreeMap::new();
    let mut command_types: Vec<(&TypeDefinition, ParsedCliCommand)> = Vec::new();

    for ty in &ir.types {
        if ty.kind == TypeKind::InputObject && ty.directives.contains_key("cliCommand") {
            let parsed = parse_cli_command(ty)?;
            command_types.push((ty, parsed));
        } else if ty.kind == TypeKind::Object && ty.directives.contains_key("cliResult") {
            let spec = parse_cli_result(ty)?;
            cli_results_by_type.insert(ty.name.clone(), spec);
        } else if ty.kind == TypeKind::Object && ty.directives.contains_key("parley_vous_message") {
            let spec = parse_parley_vous_message(ty)?;
            parley_messages_by_type.insert(ty.name.clone(), spec);
        } else {
            check_non_cli_type_directives(ty)?;
        }
    }

    let mut emits_ctx = EmittedResults {
        cli_results: &cli_results_by_type,
        parley_messages: &parley_messages_by_type,
        used_parley: BTreeMap::new(),
    };
    let mut commands = Vec::with_capacity(command_types.len());
    for (ty, parsed_cmd) in command_types {
        commands.push(lower_command(ty, parsed_cmd, &type_index, &mut emits_ctx)?);
    }

    let used_parley = emits_ctx.used_parley;
    let mut results: Vec<ResultSpec> = cli_results_by_type.into_values().collect();
    results.extend(used_parley.into_values());
    let types = collect_reachable_types(ir, &commands, &results, &type_index)?;

    let canon = CanonV1 {
        format: FORMAT_V1.to_owned(),
        profile: PROFILE_V1.to_owned(),
        tool,
        commands,
        results,
        types,
    };
    Ok(validate_canon(&canon)?)
}

struct EmittedResults<'a> {
    cli_results: &'a BTreeMap<String, ResultSpec>,
    parley_messages: &'a BTreeMap<String, ResultSpec>,
    used_parley: BTreeMap<String, ResultSpec>,
}

fn lower_command(
    ty: &TypeDefinition,
    parsed: ParsedCliCommand,
    type_index: &BTreeMap<&str, &TypeDefinition>,
    emits_ctx: &mut EmittedResults<'_>,
) -> Result<CommandSpec, LoweringError> {
    let mut positionals = Vec::new();
    let mut flags = Vec::new();
    let mut exclusive_map: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for field in &ty.fields {
        let field_site = format!("{}.{}", ty.name, field.name);
        for key in field.directives.keys() {
            if !matches!(key.as_str(), "pos" | "flag" | "exclusive") {
                return Err(LoweringError::UnknownDirective {
                    directive: key.clone(),
                    site: format!("field `{field_site}`"),
                });
            }
        }

        let pos_dir = field.directives.get("pos");
        let flag_dir = field.directives.get("flag");
        let arg_type = lower_arg_type(&field.r#type, &field_site, type_index)?;

        match (pos_dir, flag_dir) {
            (Some(_), Some(_)) => {
                return Err(LoweringError::ConflictingBindings { field: field_site });
            }
            (None, None) => {
                return Err(LoweringError::MissingBinding { field: field_site });
            }
            (Some(raw_pos), None) => {
                if arg_type.kind == wesley_cli_canon::ArgTypeKind::Scalar
                    && arg_type.name == "Boolean"
                {
                    return Err(LoweringError::UnsupportedType {
                        type_name: "Boolean".to_owned(),
                        site: field_site,
                        detail: "Boolean is flag-only in cli/v1".to_owned(),
                    });
                }
                if field.default_value.is_some() {
                    return Err(LoweringError::InvalidDefault {
                        field: field_site,
                        detail: "positional arguments cannot declare defaults".to_owned(),
                    });
                }
                let (index, rest) = parse_pos(&field_site, raw_pos)?;
                positionals.push(PositionalSpec {
                    index,
                    rest,
                    name: field.name.clone(),
                    arg_type,
                    description: field.description.clone(),
                });
            }
            (None, Some(raw_flag)) => {
                let (long, short) = parse_flag(&field_site, raw_flag)?;
                let default = lower_flag_default(
                    field.default_value.as_ref(),
                    &arg_type,
                    &field_site,
                    type_index,
                )?;
                flags.push(FlagSpec {
                    long,
                    short,
                    name: field.name.clone(),
                    arg_type,
                    default,
                    description: field.description.clone(),
                });
            }
        }

        if let Some(raw_excl) = field.directives.get("exclusive") {
            let group = parse_exclusive(&field_site, raw_excl)?;
            exclusive_map
                .entry(group)
                .or_default()
                .push(field.name.clone());
        }
    }

    let exclusive_groups = exclusive_map
        .into_iter()
        .map(|(group, members)| ExclusiveGroupSpec { group, members })
        .collect();

    let emits = parsed
        .emits
        .into_iter()
        .map(|target| {
            let spec = if let Some(spec) = emits_ctx.cli_results.get(&target) {
                spec
            } else if let Some(spec) = emits_ctx.parley_messages.get(&target) {
                emits_ctx
                    .used_parley
                    .entry(target.clone())
                    .or_insert_with(|| spec.clone())
            } else {
                return Err(LoweringError::UnresolvedResultType {
                    command: parsed.id.clone(),
                    target,
                });
            };
            Ok(ResultRef {
                id: spec.id.clone(),
                version: spec.version.clone(),
            })
        })
        .collect::<Result<Vec<_>, LoweringError>>()?;

    let path = parsed.id.split('.').map(ToOwned::to_owned).collect();

    Ok(CommandSpec {
        id: parsed.id,
        path,
        args_type: ty.name.clone(),
        intent: parsed.intent,
        description: ty.description.clone(),
        idempotent: parsed.idempotent,
        network: parsed.network,
        positionals,
        flags,
        exclusive_groups,
        emits,
    })
}
