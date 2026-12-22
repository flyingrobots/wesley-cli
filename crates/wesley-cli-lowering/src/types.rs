//! Type admission, default validation, and reachable type graph collection.

use crate::LoweringError;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use wesley_cli_canon::{
    ArgType, ArgTypeKind, CommandSpec, EnumDef, EnumValueDef, FlagDefault, ObjectDef,
    ObjectFieldDef, ResultSpec, ScalarKind, TypeDef, TypeRef,
};
use wesley_ir::{TypeDefinition, TypeKind, TypeReference, WesleyIR};

pub(crate) fn lower_arg_type(
    ty_ref: &TypeReference,
    site: &str,
    type_index: &BTreeMap<&str, &TypeDefinition>,
) -> Result<ArgType, LoweringError> {
    if ty_ref.list_wrappers.len() > 1 || ty_ref.leaf_nullable.is_some() {
        return Err(LoweringError::UnsupportedType {
            type_name: ty_ref.base.clone(),
            site: site.to_owned(),
            detail: "nested lists are not supported in cli/v1".to_owned(),
        });
    }
    if ty_ref.is_list && ty_ref.list_item_nullable != Some(false) {
        return Err(LoweringError::UnsupportedType {
            type_name: ty_ref.base.clone(),
            site: site.to_owned(),
            detail: "list items must be non-null (`[T!]`) in cli/v1".to_owned(),
        });
    }

    let (kind, name) = match ty_ref.base.as_str() {
        "String" | "Int" | "Boolean" => (ArgTypeKind::Scalar, ty_ref.base.clone()),
        other => match type_index.get(other) {
            Some(def) if def.kind == TypeKind::Enum => (ArgTypeKind::Enum, other.to_owned()),
            _ => {
                return Err(LoweringError::UnsupportedType {
                    type_name: ty_ref.base.clone(),
                    site: site.to_owned(),
                    detail: "only String, Int, Boolean, and declared Enum types are admitted"
                        .to_owned(),
                });
            }
        },
    };

    if kind == ArgTypeKind::Scalar && name == "Boolean" && ty_ref.is_list {
        return Err(LoweringError::UnsupportedType {
            type_name: ty_ref.base.clone(),
            site: site.to_owned(),
            detail: "Boolean lists are not supported in cli/v1".to_owned(),
        });
    }

    Ok(ArgType {
        kind,
        name,
        list: ty_ref.is_list,
        required: !ty_ref.nullable,
    })
}

pub(crate) fn lower_flag_default(
    default_value: Option<&Value>,
    arg_type: &ArgType,
    field_site: &str,
    type_index: &BTreeMap<&str, &TypeDefinition>,
) -> Result<Option<FlagDefault>, LoweringError> {
    if let Some(Value::Null) = default_value {
        return Err(LoweringError::InvalidDefault {
            field: field_site.to_owned(),
            detail: "explicit null defaults are not permitted in cli/v1".to_owned(),
        });
    }

    if arg_type.kind == ArgTypeKind::Scalar && arg_type.name == "Boolean" {
        if arg_type.required {
            return match default_value {
                Some(Value::Bool(false)) => Ok(Some(FlagDefault::Boolean(false))),
                _ => Err(LoweringError::InvalidDefault {
                    field: field_site.to_owned(),
                    detail: "required Boolean! flag must declare `= false`".to_owned(),
                }),
            };
        }
        if default_value.is_some() {
            return Err(LoweringError::InvalidDefault {
                field: field_site.to_owned(),
                detail: "optional Boolean flag cannot declare a default".to_owned(),
            });
        }
        return Ok(None);
    }

    let Some(raw) = default_value else {
        return Ok(None);
    };

    if !arg_type.required || arg_type.list {
        return Err(LoweringError::InvalidDefault {
            field: field_site.to_owned(),
            detail: "defaults are only permitted on non-null scalar or enum flags".to_owned(),
        });
    }

    match (arg_type.kind, arg_type.name.as_str(), raw) {
        (ArgTypeKind::Scalar, "String", Value::String(s)) => {
            Ok(Some(FlagDefault::String(s.clone())))
        }
        (ArgTypeKind::Scalar, "Int", Value::Number(n)) => {
            let Some(val) = n.as_i64().and_then(|v| i32::try_from(v).ok()) else {
                return Err(LoweringError::InvalidDefault {
                    field: field_site.to_owned(),
                    detail: "Int default must be a signed 32-bit integer".to_owned(),
                });
            };
            Ok(Some(FlagDefault::Int(val)))
        }
        (ArgTypeKind::Enum, enum_name, Value::String(member)) => {
            let Some(enum_def) = type_index.get(enum_name) else {
                return Err(LoweringError::UnsupportedType {
                    type_name: enum_name.to_owned(),
                    site: field_site.to_owned(),
                    detail: "enum type not found".to_owned(),
                });
            };
            if !enum_def.enum_values.iter().any(|v| v == member) {
                return Err(LoweringError::InvalidDefault {
                    field: field_site.to_owned(),
                    detail: format!("`{member}` is not a member of enum `{enum_name}`"),
                });
            }
            Ok(Some(FlagDefault::String(member.clone())))
        }
        _ => Err(LoweringError::InvalidDefault {
            field: field_site.to_owned(),
            detail: format!("default value does not match type `{}`", arg_type.name),
        }),
    }
}

pub(crate) fn collect_reachable_types(
    ir: &WesleyIR,
    commands: &[CommandSpec],
    results: &[ResultSpec],
    type_index: &BTreeMap<&str, &TypeDefinition>,
) -> Result<Vec<TypeDef>, LoweringError> {
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = Vec::new();
    let mut collected: Vec<TypeDef> = Vec::new();

    for cmd in commands {
        for pos in &cmd.positionals {
            if pos.arg_type.kind == ArgTypeKind::Enum && visited.insert(pos.arg_type.name.clone()) {
                queue.push(pos.arg_type.name.clone());
            }
        }
        for flag in &cmd.flags {
            if flag.arg_type.kind == ArgTypeKind::Enum && visited.insert(flag.arg_type.name.clone())
            {
                queue.push(flag.arg_type.name.clone());
            }
        }
    }

    for res in results {
        if visited.insert(res.root_type.clone()) {
            queue.push(res.root_type.clone());
        }
    }

    while let Some(name) = queue.pop() {
        let def = type_index
            .get(name.as_str())
            .ok_or_else(|| LoweringError::UnsupportedType {
                type_name: name.clone(),
                site: "types".to_owned(),
                detail: "referenced type is missing from L1 IR".to_owned(),
            })?;

        match def.kind {
            TypeKind::Enum => {
                if let Some(dir) = def.directives.keys().next() {
                    return Err(LoweringError::UnknownDirective {
                        directive: dir.clone(),
                        site: format!("enum `{}`", def.name),
                    });
                }
                if let Some(member_dirs) = ir.enum_value_directives.get(&def.name) {
                    for (member, apps) in member_dirs {
                        if let Some(app) = apps.first() {
                            return Err(LoweringError::UnknownDirective {
                                directive: app.name.clone(),
                                site: format!("enum value `{}.{member}`", def.name),
                            });
                        }
                    }
                }
                collected.push(TypeDef::Enum(EnumDef {
                    name: def.name.clone(),
                    description: def.description.clone(),
                    values: def
                        .enum_values
                        .iter()
                        .map(|v| EnumValueDef {
                            name: v.clone(),
                            description: None,
                        })
                        .collect(),
                }));
            }
            TypeKind::Object => {
                for dir in def.directives.keys() {
                    if dir != "cliResult" && !dir.starts_with("parley_vous_") {
                        return Err(LoweringError::UnknownDirective {
                            directive: dir.clone(),
                            site: format!("object `{}`", def.name),
                        });
                    }
                }
                let mut fields = Vec::with_capacity(def.fields.len());
                for field in &def.fields {
                    let field_site = format!("field `{}.{}`", def.name, field.name);
                    for dir in field.directives.keys() {
                        if !dir.starts_with("parley_vous_") {
                            return Err(LoweringError::UnknownDirective {
                                directive: dir.clone(),
                                site: field_site,
                            });
                        }
                    }
                    let field_type = lower_result_type_ref(
                        &field.r#type,
                        &field_site,
                        type_index,
                        &mut visited,
                        &mut queue,
                    )?;
                    fields.push(ObjectFieldDef {
                        name: field.name.clone(),
                        field_type,
                        description: field.description.clone(),
                    });
                }
                collected.push(TypeDef::Object(ObjectDef {
                    name: def.name.clone(),
                    description: def.description.clone(),
                    fields,
                }));
            }
            other => {
                return Err(LoweringError::UnsupportedType {
                    type_name: def.name.clone(),
                    site: "types".to_owned(),
                    detail: format!("unsupported type kind `{other:?}` in reachable graph"),
                });
            }
        }
    }

    Ok(collected)
}

fn lower_result_type_ref(
    ty_ref: &TypeReference,
    site: &str,
    type_index: &BTreeMap<&str, &TypeDefinition>,
    visited: &mut BTreeSet<String>,
    queue: &mut Vec<String>,
) -> Result<TypeRef, LoweringError> {
    let leaf_nullable = if ty_ref.is_list {
        ty_ref
            .leaf_nullable
            .or(ty_ref.list_item_nullable)
            .unwrap_or(true)
    } else {
        ty_ref.nullable
    };

    let leaf = match ty_ref.base.as_str() {
        "String" => TypeRef::Scalar {
            name: ScalarKind::String,
            nullable: leaf_nullable,
        },
        "Int" => TypeRef::Scalar {
            name: ScalarKind::Int,
            nullable: leaf_nullable,
        },
        "Boolean" => TypeRef::Scalar {
            name: ScalarKind::Boolean,
            nullable: leaf_nullable,
        },
        other => match type_index.get(other) {
            Some(def) if def.kind == TypeKind::Enum => {
                if visited.insert(other.to_owned()) {
                    queue.push(other.to_owned());
                }
                TypeRef::Enum {
                    name: other.to_owned(),
                    nullable: leaf_nullable,
                }
            }
            Some(def)
                if def.kind == TypeKind::Scalar
                    && def.directives.contains_key("parley_vous_int64") =>
            {
                TypeRef::Scalar {
                    name: ScalarKind::Int,
                    nullable: leaf_nullable,
                }
            }
            Some(def)
                if def.kind == TypeKind::Scalar
                    && def.directives.contains_key("parley_vous_scalar") =>
            {
                let kind = match def
                    .directives
                    .get("parley_vous_scalar")
                    .and_then(|v| v.get("json"))
                    .and_then(serde_json::Value::as_str)
                {
                    Some("integer") => ScalarKind::Int,
                    Some("boolean") => ScalarKind::Boolean,
                    _ => ScalarKind::String,
                };
                TypeRef::Scalar {
                    name: kind,
                    nullable: leaf_nullable,
                }
            }
            Some(def) if def.kind == TypeKind::Object => {
                if visited.insert(other.to_owned()) {
                    queue.push(other.to_owned());
                }
                TypeRef::Object {
                    name: other.to_owned(),
                    nullable: leaf_nullable,
                }
            }
            _ => {
                return Err(LoweringError::UnsupportedType {
                    type_name: ty_ref.base.clone(),
                    site: site.to_owned(),
                    detail: "unsupported scalar or non-object/enum type in result".to_owned(),
                });
            }
        },
    };

    if !ty_ref.is_list {
        return Ok(leaf);
    }

    if ty_ref.list_wrappers.is_empty() {
        return Ok(TypeRef::List {
            element: Box::new(leaf),
            nullable: ty_ref.nullable,
        });
    }

    let mut wrapped = leaf;
    for wrapper in ty_ref.list_wrappers.iter().rev() {
        wrapped = TypeRef::List {
            element: Box::new(wrapped),
            nullable: wrapper.nullable,
        };
    }
    Ok(wrapped)
}
