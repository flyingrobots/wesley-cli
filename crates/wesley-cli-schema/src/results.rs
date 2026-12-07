//! Result payload schema emission (RFC 0001 §6.1).

use crate::{DRAFT_2020_12_SCHEMA, ResultSchema, SchemaError};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use wesley_cli_canon::{EnumDef, ObjectDef, ResultSpec, ScalarKind, TypeRef};

/// Builds a closed Draft 2020-12 JSON Schema for a declared [`ResultSpec`].
pub(crate) fn build_result_schema(
    result: &ResultSpec,
    enums: &BTreeMap<String, &EnumDef>,
    objects: &BTreeMap<String, &ObjectDef>,
) -> Result<ResultSchema, SchemaError> {
    let Some(root_obj) = objects.get(&result.root_type) else {
        return Err(SchemaError::UnresolvedType {
            name: result.root_type.clone(),
        });
    };

    let mut needed_enums = BTreeSet::new();
    let mut needed_objects = BTreeSet::new();
    collect_object_deps(root_obj, objects, &mut needed_enums, &mut needed_objects)?;

    let mut root = build_object_map(root_obj);
    root.insert(
        "$schema".to_owned(),
        Value::String(DRAFT_2020_12_SCHEMA.to_owned()),
    );
    root.insert("title".to_owned(), Value::String(root_obj.name.clone()));

    let mut defs = Map::new();
    for enum_name in needed_enums {
        let Some(enum_def) = enums.get(&enum_name) else {
            return Err(SchemaError::UnresolvedType { name: enum_name });
        };
        defs.insert(enum_name, build_enum_def(enum_def));
    }
    for obj_name in needed_objects {
        let Some(obj_def) = objects.get(&obj_name) else {
            return Err(SchemaError::UnresolvedType { name: obj_name });
        };
        defs.insert(obj_name, Value::Object(build_object_map(obj_def)));
    }
    if !defs.is_empty() {
        root.insert("$defs".to_owned(), Value::Object(defs));
    }

    Ok(ResultSchema {
        id: result.id.clone(),
        version: result.version.clone(),
        root_type: result.root_type.clone(),
        schema: Value::Object(root),
    })
}

fn collect_object_deps(
    obj: &ObjectDef,
    objects: &BTreeMap<String, &ObjectDef>,
    needed_enums: &mut BTreeSet<String>,
    needed_objects: &mut BTreeSet<String>,
) -> Result<(), SchemaError> {
    for field in &obj.fields {
        collect_type_ref_deps(&field.field_type, objects, needed_enums, needed_objects)?;
    }
    Ok(())
}

fn collect_type_ref_deps(
    ty: &TypeRef,
    objects: &BTreeMap<String, &ObjectDef>,
    needed_enums: &mut BTreeSet<String>,
    needed_objects: &mut BTreeSet<String>,
) -> Result<(), SchemaError> {
    match ty {
        TypeRef::Scalar { .. } => Ok(()),
        TypeRef::Enum { name, .. } => {
            needed_enums.insert(name.clone());
            Ok(())
        }
        TypeRef::Object { name, .. } => {
            if needed_objects.insert(name.clone()) {
                let Some(nested) = objects.get(name) else {
                    return Err(SchemaError::UnresolvedType { name: name.clone() });
                };
                collect_object_deps(nested, objects, needed_enums, needed_objects)?;
            }
            Ok(())
        }
        TypeRef::List { element, .. } => {
            collect_type_ref_deps(element, objects, needed_enums, needed_objects)
        }
    }
}

fn build_object_map(obj: &ObjectDef) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(desc) = &obj.description {
        map.insert("description".to_owned(), Value::String(desc.clone()));
    }
    map.insert("type".to_owned(), Value::String("object".to_owned()));
    map.insert("additionalProperties".to_owned(), Value::Bool(false));

    let mut properties = Map::new();
    let mut required = Vec::with_capacity(obj.fields.len());

    for field in &obj.fields {
        let mut field_schema = build_type_ref_map(&field.field_type);
        if let Some(desc) = &field.description {
            field_schema.insert("description".to_owned(), Value::String(desc.clone()));
        }
        properties.insert(field.name.clone(), Value::Object(field_schema));
        required.push(field.name.clone());
    }

    required.sort();
    map.insert("properties".to_owned(), Value::Object(properties));
    map.insert(
        "required".to_owned(),
        Value::Array(required.into_iter().map(Value::String).collect()),
    );
    map
}

fn build_enum_def(enum_def: &EnumDef) -> Value {
    let mut map = Map::new();
    if let Some(desc) = &enum_def.description {
        map.insert("description".to_owned(), Value::String(desc.clone()));
    }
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
    Value::Object(map)
}

fn build_type_ref_map(ty: &TypeRef) -> Map<String, Value> {
    match ty {
        TypeRef::Scalar { name, nullable } => build_scalar_map(*name, *nullable),
        TypeRef::Enum { name, nullable } | TypeRef::Object { name, nullable } => {
            build_ref_map(name, *nullable)
        }
        TypeRef::List { element, nullable } => {
            let mut map = Map::new();
            map.insert("type".to_owned(), type_with_null("array", *nullable));
            map.insert(
                "items".to_owned(),
                Value::Object(build_type_ref_map(element)),
            );
            map
        }
    }
}

fn build_scalar_map(kind: ScalarKind, nullable: bool) -> Map<String, Value> {
    let mut map = Map::new();
    match kind {
        ScalarKind::String => {
            map.insert("type".to_owned(), type_with_null("string", nullable));
        }
        ScalarKind::Int => {
            map.insert("type".to_owned(), type_with_null("integer", nullable));
            map.insert("minimum".to_owned(), Value::from(i32::MIN));
            map.insert("maximum".to_owned(), Value::from(i32::MAX));
        }
        ScalarKind::Boolean => {
            map.insert("type".to_owned(), type_with_null("boolean", nullable));
        }
    }
    map
}

fn build_ref_map(name: &str, nullable: bool) -> Map<String, Value> {
    let mut ref_map = Map::new();
    ref_map.insert("$ref".to_owned(), Value::String(format!("#/$defs/{name}")));
    if !nullable {
        return ref_map;
    }

    let mut null_map = Map::new();
    null_map.insert("type".to_owned(), Value::String("null".to_owned()));

    let mut any_of = Map::new();
    any_of.insert(
        "anyOf".to_owned(),
        Value::Array(vec![Value::Object(ref_map), Value::Object(null_map)]),
    );
    any_of
}

fn type_with_null(base: &str, nullable: bool) -> Value {
    if nullable {
        Value::Array(vec![
            Value::String(base.to_owned()),
            Value::String("null".to_owned()),
        ])
    } else {
        Value::String(base.to_owned())
    }
}
