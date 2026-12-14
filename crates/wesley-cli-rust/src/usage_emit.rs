//! Deterministic LF-only usage text renderer for generated Rust CLI modules (RFC 0001 §6).
//!
//! This module owns building usage text for the root node, every non-leaf branch prefix,
//! and every leaf command in `CanonV1`, and emitting `pub fn render_usage(...)`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use wesley_cli_canon::{ArgType, ArgTypeKind, CanonV1, CommandSpec, EnumDef, FlagDefault, TypeDef};

/// Emit `USAGE_ROOT` and `pub fn render_usage(...)` into `out`.
pub(crate) fn emit_render_usage(out: &mut String, canon: &CanonV1) {
    let usage_map = build_usage_map(canon);
    let root_text = usage_map.get("").map_or("", String::as_str);

    let _ = writeln!(out, "const USAGE_ROOT: &str = {root_text:?};\n");
    out.push_str(
        "pub fn render_usage(command: ::std::option::Option<&str>) -> &'static str {\n\
         \x20   match command {\n",
    );
    for (node_id, text) in &usage_map {
        if node_id.is_empty() {
            continue;
        }
        let _ = writeln!(
            out,
            "        ::std::option::Option::Some({node_id:?}) => {text:?},"
        );
    }
    out.push_str(
        "        _ => USAGE_ROOT,\n\
         \x20   }\n\
         }\n\n",
    );
}

fn build_usage_map(canon: &CanonV1) -> BTreeMap<String, String> {
    let mut enums: BTreeMap<&str, &EnumDef> = BTreeMap::new();
    for ty in &canon.types {
        if let TypeDef::Enum(def) = ty {
            enums.insert(def.name.as_str(), def);
        }
    }

    let mut branch_children: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    branch_children.insert(String::new(), BTreeSet::new());

    for cmd in &canon.commands {
        let mut prefix = String::new();
        for seg in &cmd.path {
            branch_children
                .entry(prefix.clone())
                .or_default()
                .insert(seg.clone());
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(seg);
        }
    }

    let leaf_by_id: BTreeMap<&str, &CommandSpec> = canon
        .commands
        .iter()
        .map(|cmd| (cmd.id.as_str(), cmd))
        .collect();

    let mut usage_map = BTreeMap::new();

    usage_map.insert(
        String::new(),
        normalize_lf(render_root_usage(canon, branch_children.get(""))),
    );

    for (node_id, children) in &branch_children {
        if node_id.is_empty() || leaf_by_id.contains_key(node_id.as_str()) {
            continue;
        }
        usage_map.insert(
            node_id.clone(),
            normalize_lf(render_branch_usage(canon, node_id, children)),
        );
    }

    for cmd in &canon.commands {
        usage_map.insert(
            cmd.id.clone(),
            normalize_lf(render_leaf_usage(canon, cmd, &enums)),
        );
    }

    usage_map
}

fn normalize_lf(raw: String) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

fn render_root_usage(canon: &CanonV1, children: Option<&BTreeSet<String>>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{} {}", canon.tool.name, canon.tool.version);
    let _ = writeln!(out, "{}", canon.tool.intent);
    if let Some(desc) = &canon.tool.description {
        let _ = writeln!(out, "{desc}");
    }
    let _ = writeln!(out, "\nUsage: {} <command>", canon.tool.name);

    if let Some(subs) = children
        && !subs.is_empty()
    {
        out.push_str("\nCommands:\n");
        for sub in subs {
            let _ = writeln!(out, "  {sub}");
        }
    }

    out.push_str("\nControls:\n  -h, --help\n  --version\n");
    out
}

fn render_branch_usage(canon: &CanonV1, node_id: &str, children: &BTreeSet<String>) -> String {
    let path_str = node_id.replace('.', " ");
    let mut out = String::new();
    let _ = writeln!(out, "{} {path_str}", canon.tool.name);
    let _ = writeln!(out, "{}", canon.tool.intent);
    let _ = writeln!(out, "\nUsage: {} {path_str} <command>", canon.tool.name);

    if !children.is_empty() {
        out.push_str("\nCommands:\n");
        for sub in children {
            let _ = writeln!(out, "  {sub}");
        }
    }

    out.push_str("\nControls:\n  -h, --help\n");
    out
}

fn render_leaf_usage(
    canon: &CanonV1,
    cmd: &CommandSpec,
    enums: &BTreeMap<&str, &EnumDef>,
) -> String {
    let path_str = cmd.path.join(" ");
    let mut out = String::new();
    let _ = writeln!(out, "{} {path_str}", canon.tool.name);
    let _ = writeln!(out, "{}", cmd.intent);
    if let Some(desc) = &cmd.description {
        let _ = writeln!(out, "{desc}");
    }

    let mut usage_line = format!("Usage: {} {path_str}", canon.tool.name);
    if !cmd.flags.is_empty() {
        usage_line.push_str(" [OPTIONS]");
    }
    for pos in &cmd.positionals {
        let token = if pos.rest {
            if pos.arg_type.required {
                format!("<{}...>", pos.name)
            } else {
                format!("[{}...]", pos.name)
            }
        } else if pos.arg_type.required {
            format!("<{}>", pos.name)
        } else {
            format!("[{}]", pos.name)
        };
        usage_line.push(' ');
        usage_line.push_str(&token);
    }
    let _ = writeln!(out, "\n{usage_line}");

    if !cmd.positionals.is_empty() {
        out.push_str("\nArguments:\n");
        for pos in &cmd.positionals {
            let ty = format_arg_type(&pos.arg_type, enums);
            let arity = if pos.rest { "rest" } else { "single" };
            let req = if pos.arg_type.required {
                "required"
            } else {
                "optional"
            };
            let _ = writeln!(out, "  {}: {ty} ({arity}, {req})", pos.name);
        }
    }

    if !cmd.flags.is_empty() {
        out.push_str("\nOptions:\n");
        for flag in &cmd.flags {
            let names = match &flag.short {
                Some(short) => format!("{short}, {}", flag.long),
                None => flag.long.clone(),
            };
            let ty = format_arg_type(&flag.arg_type, enums);
            let def = match &flag.default {
                Some(FlagDefault::String(s)) => format!(" [default: {s}]"),
                Some(FlagDefault::Int(n)) => format!(" [default: {n}]"),
                Some(FlagDefault::Boolean(b)) => format!(" [default: {b}]"),
                None => String::new(),
            };
            let req = if flag.arg_type.required && flag.default.is_none() {
                " [required]"
            } else {
                ""
            };
            let _ = writeln!(out, "  {names} <{ty}>{req}{def}");
        }
    }

    if !cmd.exclusive_groups.is_empty() {
        out.push_str("\nExclusive groups:\n");
        for grp in &cmd.exclusive_groups {
            let _ = writeln!(out, "  {}: {}", grp.group, grp.members.join(", "));
        }
    }

    out.push_str("\nControls:\n  -h, --help\n");
    out
}

fn format_arg_type(arg_type: &ArgType, enums: &BTreeMap<&str, &EnumDef>) -> String {
    let base = match arg_type.kind {
        ArgTypeKind::Scalar => arg_type.name.clone(),
        ArgTypeKind::Enum => {
            if let Some(def) = enums.get(arg_type.name.as_str()) {
                let vals: Vec<&str> = def.values.iter().map(|v| v.name.as_str()).collect();
                format!("{} ({})", arg_type.name, vals.join("|"))
            } else {
                arg_type.name.clone()
            }
        }
    };
    if arg_type.list {
        format!("{base}[]")
    } else {
        base
    }
}
