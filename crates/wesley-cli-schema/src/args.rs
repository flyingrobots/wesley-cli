//! Command argument domain and invocation union schema emission (RFC 0001 §6.1).

use crate::{DRAFT_2020_12_SCHEMA, SchemaError};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use wesley_cli_canon::{
    ArgType, ArgTypeKind, CommandSpec, EnumDef, ExclusiveGroupSpec, FlagDefault,
};

/// Builds the Draft 2020-12 schema for a single command's normalized argument object.
pub(crate) fn build_command_args_schema(
    cmd: &CommandSpec,
    enums: &BTreeMap<String, &EnumDef>,
    include_dialect: bool,
) -> Result<Value, SchemaError> {
    let mut obj = Map::new();
    if include_dialect {
        obj.insert(
            "$schema".to_owned(),
            Value::String(DRAFT_2020_12_SCHEMA.to_owned()),
        );
    }
    obj.insert("title".to_owned(), Value::String(cmd.args_type.clone()));
    if let Some(desc) = &cmd.description {
        obj.insert("description".to_owned(), Value::String(desc.clone()));
    }
    obj.insert("type".to_owned(), Value::String("object".to_owned()));
    obj.insert("additionalProperties".to_owned(), Value::Bool(false));

    let mut properties = Map::new();
    let mut required = Vec::new();

    for pos in &cmd.positionals {
        let prop = build_arg_property(&pos.arg_type, pos.description.as_deref(), None, enums)?;
        properties.insert(pos.name.clone(), prop);
        if pos.arg_type.required {
            required.push(pos.name.clone());
        }
    }

    for flag in &cmd.flags {
        let prop = build_arg_property(
            &flag.arg_type,
            flag.description.as_deref(),
            flag.default.as_ref(),
            enums,
        )?;
        properties.insert(flag.name.clone(), prop);
        if flag.arg_type.required {
            required.push(flag.name.clone());
        }
    }

    required.sort();
    obj.insert("properties".to_owned(), Value::Object(properties));
    if !required.is_empty() {
        obj.insert(
            "required".to_owned(),
            Value::Array(required.into_iter().map(Value::String).collect()),
        );
    }

    let exclusions = build_exclusive_constraints(&cmd.exclusive_groups);
    if !exclusions.is_empty() {
        obj.insert("allOf".to_owned(), Value::Array(exclusions));
    }

    Ok(Value::Object(obj))
}

/// Builds the closed tagged `oneOf` invocation union schema across all commands.
pub(crate) fn build_invocation_schema(
    commands: &[CommandSpec],
    enums: &BTreeMap<String, &EnumDef>,
) -> Result<Value, SchemaError> {
    let mut variants = Vec::with_capacity(commands.len());
    for cmd in commands {
        let args_schema = build_command_args_schema(cmd, enums, false)?;

        let mut command_const = Map::new();
        command_const.insert("const".to_owned(), Value::String(cmd.id.clone()));

        let mut props = Map::new();
        props.insert("args".to_owned(), args_schema);
        props.insert("command".to_owned(), Value::Object(command_const));

        let mut arm = Map::new();
        arm.insert("type".to_owned(), Value::String("object".to_owned()));
        arm.insert("additionalProperties".to_owned(), Value::Bool(false));
        arm.insert("properties".to_owned(), Value::Object(props));
        arm.insert(
            "required".to_owned(),
            Value::Array(vec![
                Value::String("args".to_owned()),
                Value::String("command".to_owned()),
            ]),
        );
        variants.push(Value::Object(arm));
    }

    let mut root = Map::new();
    root.insert(
        "$schema".to_owned(),
        Value::String(DRAFT_2020_12_SCHEMA.to_owned()),
    );
    root.insert("oneOf".to_owned(), Value::Array(variants));
    Ok(Value::Object(root))
}

fn build_arg_property(
    arg_type: &ArgType,
    description: Option<&str>,
    default: Option<&FlagDefault>,
    enums: &BTreeMap<String, &EnumDef>,
) -> Result<Value, SchemaError> {
    let base = build_arg_base_schema(arg_type, enums)?;
    let mut prop = if arg_type.list {
        let mut arr = Map::new();
        arr.insert("type".to_owned(), Value::String("array".to_owned()));
        arr.insert("items".to_owned(), base);
        arr.insert("minItems".to_owned(), Value::from(1_u64));
        arr
    } else {
        match base {
            Value::Object(map) => map,
            other => {
                let mut map = Map::new();
                map.insert("const".to_owned(), other);
                map
            }
        }
    };

    if let Some(desc) = description {
        prop.insert("description".to_owned(), Value::String(desc.to_owned()));
    }
    if let Some(def) = default {
        prop.insert("default".to_owned(), flag_default_to_value(def));
    }

    Ok(Value::Object(prop))
}

fn build_arg_base_schema(
    arg_type: &ArgType,
    enums: &BTreeMap<String, &EnumDef>,
) -> Result<Value, SchemaError> {
    let mut map = Map::new();
    match arg_type.kind {
        ArgTypeKind::Scalar => match arg_type.name.as_str() {
            "String" => {
                map.insert("type".to_owned(), Value::String("string".to_owned()));
            }
            "Int" => {
                map.insert("type".to_owned(), Value::String("integer".to_owned()));
                map.insert("minimum".to_owned(), Value::from(i32::MIN));
                map.insert("maximum".to_owned(), Value::from(i32::MAX));
            }
            "Boolean" => {
                if arg_type.required {
                    map.insert("type".to_owned(), Value::String("boolean".to_owned()));
                } else {
                    // Optional Boolean switches are either absent or literal `true`.
                    map.insert("const".to_owned(), Value::Bool(true));
                }
            }
            other => {
                return Err(SchemaError::UnsupportedScalar {
                    name: other.to_owned(),
                });
            }
        },
        ArgTypeKind::Enum => {
            let Some(enum_def) = enums.get(&arg_type.name) else {
                return Err(SchemaError::UnresolvedType {
                    name: arg_type.name.clone(),
                });
            };
            map.insert("type".to_owned(), Value::String("string".to_owned()));
            map.insert(
                "enum".to_owned(),
                Value::Array(
                    enum_def
                        .values
                        .iter()
                        .map(|v| Value::String(v.name.clone()))
                        .collect(),
                ),
            );
        }
    }
    Ok(Value::Object(map))
}

fn build_exclusive_constraints(groups: &[ExclusiveGroupSpec]) -> Vec<Value> {
    let mut all_of = Vec::new();
    for group in groups {
        for (idx, left) in group.members.iter().enumerate() {
            for right in group.members.iter().skip(idx.saturating_add(1)) {
                let mut req = Map::new();
                req.insert(
                    "required".to_owned(),
                    Value::Array(vec![
                        Value::String(left.clone()),
                        Value::String(right.clone()),
                    ]),
                );
                let mut not_obj = Map::new();
                not_obj.insert("not".to_owned(), Value::Object(req));
                all_of.push(Value::Object(not_obj));
            }
        }
    }
    all_of
}

fn flag_default_to_value(default: &FlagDefault) -> Value {
    match default {
        FlagDefault::String(s) => Value::String(s.clone()),
        FlagDefault::Int(n) => Value::from(*n),
        FlagDefault::Boolean(b) => Value::Bool(*b),
    }
}
