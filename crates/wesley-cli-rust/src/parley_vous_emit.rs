//! Emit Parley-vous native adapter glue (`CliArgs::to_resolved_json` and export collision checks).
//!
//! This module owns generating the `#[cfg(unix)]` resolved-argument JSON serializer for
//! `Target::ParleyVous` and validating that contract types do not collide with the native
//! adapter's exported symbols.

use crate::{Error, types_emit};
use std::fmt::Write as _;
use wesley_cli_canon::{ArgType, ArgTypeKind, CanonV1, CommandSpec, TypeDef};

pub(crate) const PARLEY_VOUS_EXPORTS: &[&str] = &[
    "CommandPolicy",
    "PreparedRun",
    "Records",
    "RunOutcome",
    "StrippedArgs",
    "WriterFlags",
];

/// Validate Parley-vous-specific admission rules (only reserved `parley-vous.*` result IDs
/// and collisions with Parley-vous adapter exports are rejected).
pub(crate) fn validate_parley_vous_canon(canon: &CanonV1) -> Result<(), Error> {
    for command in &canon.commands {
        if command
            .emits
            .iter()
            .any(|result| result.id.starts_with("parley-vous."))
        {
            return Err(Error::Unsupported(
                command.id.clone(),
                "reserved writer result",
            ));
        }
        check_not_parley_vous_export(&command.args_type)?;
    }
    for ty in &canon.types {
        let name = match ty {
            TypeDef::Enum(def) => def.name.as_str(),
            TypeDef::Object(def) => def.name.as_str(),
        };
        check_not_parley_vous_export(name)?;
    }
    for result in &canon.results {
        check_not_parley_vous_export(&result.root_type)?;
    }
    Ok(())
}

fn check_not_parley_vous_export(name: &str) -> Result<(), Error> {
    if PARLEY_VOUS_EXPORTS.contains(&name) {
        return Err(Error::InvalidIdentifier {
            name: name.to_owned(),
            reason: "collides with built-in Parley-vous Rust export",
        });
    }
    Ok(())
}

/// Append `#[cfg(unix)] impl CliArgs { pub fn to_resolved_json(&self) -> ... }` into `out`.
pub(crate) fn append_resolved_json_impl(out: &mut String, canon: &CanonV1) -> Result<(), Error> {
    out.push_str(
        "#[cfg(unix)]\n\
         impl CliArgs {\n\
         \x20   /// Serialize the resolved typed invocation into a JSON object matching\n\
         \x20   /// `INVOCATION_SCHEMA_JSON`, suitable for `StartConfiguration.resolved`.\n\
         \x20   pub fn to_resolved_json(\n\
         \x20       &self,\n\
         \x20   ) -> ::serde_json::Map<::std::string::String, ::serde_json::Value> {\n\
         \x20       let mut root = ::serde_json::Map::new();\n\
         \x20       root.insert(\n\
         \x20           ::std::string::String::from(\"command\"),\n\
         \x20           ::serde_json::Value::String(::std::string::String::from(self.command_id())),\n\
         \x20       );\n\
         \x20       let args_map = match self {\n",
    );

    for cmd in &canon.commands {
        append_command_resolved_arm(out, cmd)?;
    }

    out.push_str(
        "        };\n\
         \x20       root.insert(\n\
         \x20           ::std::string::String::from(\"args\"),\n\
         \x20           ::serde_json::Value::Object(args_map),\n\
         \x20       );\n\
         \x20       root\n\
         \x20   }\n\
         }\n",
    );
    Ok(())
}

fn append_command_resolved_arm(out: &mut String, cmd: &CommandSpec) -> Result<(), Error> {
    let variant = types_emit::command_id_to_variant(&cmd.id)?;
    let mut fields: Vec<(&str, String, &ArgType)> =
        Vec::with_capacity(cmd.positionals.len().saturating_add(cmd.flags.len()));

    for pos in &cmd.positionals {
        fields.push((
            pos.name.as_str(),
            types_emit::to_field_ident(&pos.name)?,
            &pos.arg_type,
        ));
    }
    for flag in &cmd.flags {
        fields.push((
            flag.name.as_str(),
            types_emit::to_field_ident(&flag.name)?,
            &flag.arg_type,
        ));
    }
    fields.sort_by(|a, b| a.0.cmp(b.0));

    if fields.is_empty() {
        let _ = writeln!(
            out,
            "            Self::{variant}(_) => ::serde_json::Map::new(),"
        );
        return Ok(());
    }

    let _ = writeln!(out, "            Self::{variant}(args) => {{");
    out.push_str("                let mut map = ::serde_json::Map::new();\n");
    for (canonical_name, field_ident, arg_type) in fields {
        if arg_type.required {
            let value_expr = arg_value_to_json(&format!("args.{field_ident}"), false, arg_type)?;
            let _ = writeln!(
                out,
                "                map.insert(::std::string::String::from({canonical_name:?}), {value_expr});"
            );
        } else {
            let value_expr = arg_value_to_json("val", true, arg_type)?;
            let _ = writeln!(
                out,
                "                if let ::std::option::Option::Some(val) = &args.{field_ident} {{\n\
                 \x20                   map.insert(::std::string::String::from({canonical_name:?}), {value_expr});\n\
                 \x20               }}"
            );
        }
    }
    out.push_str("                map\n");
    out.push_str("            }\n");
    Ok(())
}

fn arg_value_to_json(binding: &str, is_ref: bool, arg_type: &ArgType) -> Result<String, Error> {
    if arg_type.list {
        let item_expr = scalar_to_json("item", true, arg_type)?;
        Ok(format!(
            "::serde_json::Value::Array({binding}.iter().map(|item| {item_expr}).collect())"
        ))
    } else {
        scalar_to_json(binding, is_ref, arg_type)
    }
}

fn scalar_to_json(binding: &str, is_ref: bool, arg_type: &ArgType) -> Result<String, Error> {
    match arg_type.kind {
        ArgTypeKind::Scalar => match arg_type.name.as_str() {
            "String" => Ok(format!("::serde_json::Value::String({binding}.clone())")),
            "Int" => {
                let expr = if is_ref {
                    format!("*{binding}")
                } else {
                    binding.to_owned()
                };
                Ok(format!("::serde_json::Value::from({expr})"))
            }
            "Boolean" => {
                let expr = if is_ref {
                    format!("*{binding}")
                } else {
                    binding.to_owned()
                };
                Ok(format!("::serde_json::Value::Bool({expr})"))
            }
            _ => Err(Error::InvalidIdentifier {
                name: arg_type.name.clone(),
                reason: "unsupported scalar type in cli/v1",
            }),
        },
        ArgTypeKind::Enum => Ok(format!(
            "::serde_json::Value::String(::std::string::String::from({binding}.as_str()))"
        )),
    }
}
