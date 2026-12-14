//! Emit dependency-free Rust command-tree resolution, control actions, usage rendering,
//! and RFC 0001 §4.2 leaf token scanning.
//!
//! This module owns generating the `std`-only Rust parser module built on top of
//! `types_emit::emit_domain_types` and `usage_emit::emit_render_usage`.

use crate::{Error, types_emit, usage_emit};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use wesley_cli_canon::{
    ArgType, ArgTypeKind, CanonV1, CommandSpec, FlagDefault, FlagSpec, PositionalSpec,
    fingerprint_v1,
};

enum TreeNode<'a> {
    Branch {
        prefix: String,
        children: BTreeMap<&'a str, TreeNode<'a>>,
    },
    Leaf(&'a str),
}

struct LeafEmitCtx<'a> {
    cmd: &'a CommandSpec,
    positionals: Vec<&'a PositionalSpec>,
    flags: Vec<&'a FlagSpec>,
    exclusive_members: BTreeSet<&'a str>,
    has_non_rest_pos: bool,
}

impl<'a> LeafEmitCtx<'a> {
    fn new(cmd: &'a CommandSpec) -> Self {
        let mut positionals: Vec<&PositionalSpec> = cmd.positionals.iter().collect();
        positionals.sort_by_key(|p| p.index);

        let mut flags: Vec<&FlagSpec> = cmd.flags.iter().collect();
        flags.sort_by(|a, b| a.long.cmp(&b.long));

        let exclusive_members: BTreeSet<&str> = cmd
            .exclusive_groups
            .iter()
            .flat_map(|g| g.members.iter().map(String::as_str))
            .collect();

        let has_non_rest_pos = positionals.iter().any(|p| !p.rest);
        Self {
            cmd,
            positionals,
            flags,
            exclusive_members,
            has_non_rest_pos,
        }
    }

    fn cmd_id(&self) -> &'a str {
        self.cmd.id.as_str()
    }
}

struct ValueStoreTarget<'a> {
    cmd_id: &'a str,
    field_name: &'a str,
    arg_type: &'a ArgType,
    raw_expr: &'a str,
    token_idx_expr: &'a str,
    target_var: &'a str,
    is_list: bool,
}

/// Emit a `std`-only Rust parser module containing domain types, usage rendering,
/// static command-tree resolution, token validation, standalone control actions,
/// and linear RFC 0001 §4.2 leaf token scanning.
pub(crate) fn emit_parser_module(canon: &CanonV1) -> Result<String, Error> {
    let fingerprint = fingerprint_v1(canon)?;
    let mut out = types_emit::emit_domain_types(canon)?;

    out.push('\n');
    let _ = writeln!(out, "pub const TOOL: &str = {:?};", canon.tool.name);
    let _ = writeln!(out, "pub const VERSION: &str = {:?};", canon.tool.version);
    let _ = writeln!(out, "pub const FINGERPRINT: &str = {fingerprint:?};\n");

    append_parser_runtime(&mut out, canon)?;
    Ok(out)
}

/// Append usage rendering, command-tree resolution, leaf scanners, `parse_cli`,
/// and `parse_cli_os` assuming `TOOL`, `VERSION`, `FINGERPRINT`, and domain types
/// have already been emitted into `out`.
pub(crate) fn append_parser_runtime(out: &mut String, canon: &CanonV1) -> Result<(), Error> {
    usage_emit::emit_render_usage(out, canon);
    out.push_str(PARSER_RUNTIME_PREFIX_RS);
    emit_command_tree(out, canon);
    out.push_str(PARSER_RESOLVE_ENTRY_BODY_RS);
    out.push_str(LEAF_SCANNER_HELPERS_RS);

    for (cmd_idx, cmd) in canon.commands.iter().enumerate() {
        emit_command_leaf_parser(out, cmd_idx, cmd)?;
    }

    emit_parse_cli_dispatch(out, &canon.commands);
    out.push_str(PARSE_CLI_OS_RS);
    Ok(())
}

fn emit_command_tree(out: &mut String, canon: &CanonV1) {
    let mut root_children: BTreeMap<&str, TreeNode<'_>> = BTreeMap::new();
    for cmd in &canon.commands {
        insert_tree_path(&mut root_children, "", &cmd.path, cmd.id.as_str());
    }

    out.push_str(
        "    enum CommandNode {\n\
         \x20       Branch {\n\
         \x20           prefix: &'static str,\n\
         \x20           children: &'static [(&'static str, CommandNode)],\n\
         \x20       },\n\
         \x20       Leaf(&'static str),\n\
         \x20   }\n\n\
         \x20   const COMMAND_TREE: CommandNode = ",
    );
    write_tree_node(
        out,
        &TreeNode::Branch {
            prefix: String::new(),
            children: root_children,
        },
        1,
    );
    out.push_str(";\n\n");
}

fn insert_tree_path<'a>(
    map: &mut BTreeMap<&'a str, TreeNode<'a>>,
    parent_prefix: &str,
    path: &'a [String],
    cmd_id: &'a str,
) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        map.insert(first.as_str(), TreeNode::Leaf(cmd_id));
    } else {
        let next_prefix = if parent_prefix.is_empty() {
            first.clone()
        } else {
            format!("{parent_prefix}.{first}")
        };
        let entry = map
            .entry(first.as_str())
            .or_insert_with(|| TreeNode::Branch {
                prefix: next_prefix.clone(),
                children: BTreeMap::new(),
            });
        if let TreeNode::Branch { children, .. } = entry {
            insert_tree_path(children, &next_prefix, rest, cmd_id);
        }
    }
}

fn write_tree_node(out: &mut String, node: &TreeNode<'_>, depth: usize) {
    match node {
        TreeNode::Leaf(id) => {
            let _ = write!(out, "CommandNode::Leaf({id:?})");
        }
        TreeNode::Branch { prefix, children } => {
            let indent = "    ".repeat(depth);
            let child_indent = "    ".repeat(depth.saturating_add(1));
            let entry_indent = "    ".repeat(depth.saturating_add(2));
            out.push_str("CommandNode::Branch {\n");
            let _ = writeln!(out, "{child_indent}prefix: {prefix:?},");
            let _ = writeln!(out, "{child_indent}children: &[");
            for (seg, child) in children {
                let _ = write!(out, "{entry_indent}({seg:?}, ");
                write_tree_node(out, child, depth.saturating_add(2));
                out.push_str("),\n");
            }
            let _ = writeln!(out, "{child_indent}],");
            let _ = write!(out, "{indent}}}");
        }
    }
}

fn emit_command_leaf_parser(
    out: &mut String,
    cmd_idx: usize,
    cmd: &CommandSpec,
) -> Result<(), Error> {
    let ctx = LeafEmitCtx::new(cmd);
    let cmd_id = ctx.cmd_id();

    let _ = writeln!(
        out,
        "fn __wesley_parse_cmd_{cmd_idx}(argv: &[::std::string::String], start_index: usize) -> ParseResult {{"
    );

    emit_leaf_state_vars(out, &ctx)?;

    out.push_str("    let mut options_enabled = true;\n");
    if ctx.has_non_rest_pos {
        out.push_str("    let mut pos_index: usize = 0;\n");
    }
    out.push_str("    let mut i: usize = start_index;\n");
    out.push_str("    while let ::std::option::Option::Some(tok) = argv.get(i) {\n");
    out.push_str("        let tok_str = tok.as_str();\n");

    // Post-delimiter positional-only mode.
    out.push_str("        if !options_enabled {\n");
    emit_positional_assign(out, &ctx, "tok_str", "i", "            ");
    if !ctx.positionals.is_empty() {
        out.push_str("            i = i.saturating_add(1);\n");
        out.push_str("            continue;\n");
    }
    out.push_str("        }\n");

    // End-of-options delimiter `--`.
    out.push_str("        if tok_str == \"--\" {\n");
    out.push_str("            options_enabled = false;\n");
    out.push_str("            i = i.saturating_add(1);\n");
    out.push_str("            continue;\n");
    out.push_str("        }\n");

    // Mixed or disallowed leaf control tokens (left-to-right before `--`).
    let _ = write!(
        out,
        "        if tok_str == \"--help\" || tok_str == \"-h\" || tok_str == \"--version\" {{\n\
         \x20           return ::std::result::Result::Err(fail(\n\
         \x20               CliDiagnostic::UnexpectedControl {{\n\
         \x20                   command: ::std::option::Option::Some({cmd_id:?}),\n\
         \x20                   command_prefix: ::std::option::Option::None,\n\
         \x20                   token_index: i,\n\
         \x20               }},\n\
         \x20               ::std::format!(\"Unexpected control token at index {{i}}.\"),\n\
         \x20               ::std::option::Option::Some({cmd_id:?}),\n\
         \x20           ));\n\
         \x20       }}\n"
    );

    // Long options (`--flag=value` and `--flag [value]`).
    out.push_str("        if tok_str.starts_with(\"--\") {\n");
    emit_long_eq_dispatch(out, &ctx);
    emit_long_flag_dispatch(out, &ctx);
    out.push_str("        }\n");

    // Short options (`-s [value]`) and negative decimal positional disambiguation (`^-[0-9]+$`).
    out.push_str("        if tok_str.starts_with('-') && tok_str.len() > 1 {\n");
    emit_short_flag_dispatch(out, &ctx);
    out.push_str("        }\n");

    // Ordinary positional token (including literal `-`).
    emit_positional_assign(out, &ctx, "tok_str", "i", "        ");
    if !ctx.positionals.is_empty() {
        out.push_str("        i = i.saturating_add(1);\n");
    }
    out.push_str("    }\n\n");

    emit_post_scan_checks_and_build(out, &ctx)?;

    out.push_str("}\n\n");
    Ok(())
}

fn emit_leaf_state_vars(out: &mut String, ctx: &LeafEmitCtx<'_>) -> Result<(), Error> {
    for (pi, pos) in ctx.positionals.iter().enumerate() {
        let scalar = types_emit::rust_scalar_type(&pos.arg_type)?;
        if pos.arg_type.list || ctx.exclusive_members.contains(pos.name.as_str()) {
            let _ = writeln!(
                out,
                "    let mut seen_pos_{pi}: ::std::option::Option<usize> = ::std::option::Option::None;"
            );
        }
        if pos.arg_type.list {
            let _ = writeln!(
                out,
                "    let mut val_pos_{pi}: ::std::vec::Vec<{scalar}> = ::std::vec::Vec::new();"
            );
        } else {
            let _ = writeln!(
                out,
                "    let mut val_pos_{pi}: ::std::option::Option<{scalar}> = ::std::option::Option::None;"
            );
        }
    }

    for (fi, flag) in ctx.flags.iter().enumerate() {
        let scalar = types_emit::rust_scalar_type(&flag.arg_type)?;
        let _ = writeln!(
            out,
            "    let mut seen_flag_{fi}: ::std::option::Option<usize> = ::std::option::Option::None;"
        );
        if flag.arg_type.list {
            let _ = writeln!(
                out,
                "    let mut val_flag_{fi}: ::std::vec::Vec<{scalar}> = ::std::vec::Vec::new();"
            );
        } else {
            let _ = writeln!(
                out,
                "    let mut val_flag_{fi}: ::std::option::Option<{scalar}> = ::std::option::Option::None;"
            );
        }
    }

    Ok(())
}

fn emit_positional_assign(
    out: &mut String,
    ctx: &LeafEmitCtx<'_>,
    tok_expr: &str,
    idx_expr: &str,
    indent: &str,
) {
    let cmd_id = ctx.cmd_id();
    if ctx.positionals.is_empty() {
        emit_unexpected_positional(out, cmd_id, idx_expr, indent);
        return;
    }

    if !ctx.has_non_rest_pos {
        if let Some(pos) = ctx.positionals.first() {
            emit_single_positional_arm(out, ctx, (0, pos), (tok_expr, idx_expr), indent);
        }
        return;
    }

    let arm_indent = format!("{indent}    ");
    let body_indent = format!("{indent}        ");
    let _ = writeln!(out, "{indent}match pos_index {{");
    for (pi, pos) in ctx.positionals.iter().enumerate() {
        let _ = writeln!(out, "{arm_indent}{pi} => {{");
        emit_single_positional_arm(out, ctx, (pi, pos), (tok_expr, idx_expr), &body_indent);
        let _ = writeln!(out, "{arm_indent}}}");
    }
    let _ = writeln!(out, "{arm_indent}_ => {{");
    emit_unexpected_positional(out, cmd_id, idx_expr, &body_indent);
    let _ = writeln!(out, "{arm_indent}}}");
    let _ = writeln!(out, "{indent}}}");
}

fn emit_single_positional_arm(
    out: &mut String,
    ctx: &LeafEmitCtx<'_>,
    pos_entry: (usize, &PositionalSpec),
    exprs: (&str, &str),
    indent: &str,
) {
    let (pi, pos) = pos_entry;
    let (tok_expr, idx_expr) = exprs;
    let target = format!("val_pos_{pi}");
    emit_value_parse_and_store(
        out,
        ValueStoreTarget {
            cmd_id: ctx.cmd_id(),
            field_name: pos.name.as_str(),
            arg_type: &pos.arg_type,
            raw_expr: tok_expr,
            token_idx_expr: idx_expr,
            target_var: &target,
            is_list: pos.arg_type.list,
        },
        indent,
    );
    if pos.arg_type.list || ctx.exclusive_members.contains(pos.name.as_str()) {
        let _ = writeln!(
            out,
            "{indent}if seen_pos_{pi}.is_none() {{ seen_pos_{pi} = ::std::option::Option::Some({idx_expr}); }}"
        );
    }
    if !pos.rest {
        let _ = writeln!(out, "{indent}pos_index = pos_index.saturating_add(1);");
    }
}

fn emit_unexpected_positional(out: &mut String, cmd_id: &str, idx_expr: &str, indent: &str) {
    let _ = write!(
        out,
        "{indent}return ::std::result::Result::Err(fail(\n\
         {indent}    CliDiagnostic::UnexpectedPositional {{\n\
         {indent}        command: {cmd_id:?},\n\
         {indent}        token_index: {idx_expr},\n\
         {indent}    }},\n\
         {indent}    ::std::format!(\"Unexpected positional argument at token index {{{idx_expr}}}.\"),\n\
         {indent}    ::std::option::Option::Some({cmd_id:?}),\n\
         {indent}));\n"
    );
}

fn emit_long_eq_dispatch(out: &mut String, ctx: &LeafEmitCtx<'_>) {
    let cmd_id = ctx.cmd_id();
    out.push_str(
        "            if let ::std::option::Option::Some((long_name, raw_val)) = tok_str.split_once('=') {\n",
    );
    if ctx.flags.is_empty() {
        out.push_str("                let _ = (long_name, raw_val);\n");
        emit_unknown_option(out, cmd_id, "                ");
        out.push_str("            }\n");
        return;
    }

    out.push_str("                match long_name {\n");
    for (fi, flag) in ctx.flags.iter().enumerate() {
        let long_name = flag.long.as_str();
        let field_name = flag.name.as_str();
        let is_bool = is_boolean_switch(flag);
        let _ = writeln!(out, "                    {long_name:?} => {{");
        if !flag.arg_type.list {
            emit_duplicate_check(out, cmd_id, field_name, fi, "                        ");
        }
        if is_bool {
            let _ = write!(
                out,
                "                        let _ = raw_val;\n\
                 \x20                       return ::std::result::Result::Err(fail(\n\
                 \x20                           CliDiagnostic::UnexpectedValue {{\n\
                 \x20                               command: {cmd_id:?},\n\
                 \x20                               field: {field_name:?},\n\
                 \x20                               token_index: i,\n\
                 \x20                           }},\n\
                 \x20                           ::std::format!(\"Unexpected value for switch {long_name} at token index {{i}}.\"),\n\
                 \x20                           ::std::option::Option::Some({cmd_id:?}),\n\
                 \x20                       ));\n"
            );
        } else {
            let target = format!("val_flag_{fi}");
            emit_value_parse_and_store(
                out,
                ValueStoreTarget {
                    cmd_id,
                    field_name,
                    arg_type: &flag.arg_type,
                    raw_expr: "raw_val",
                    token_idx_expr: "i",
                    target_var: &target,
                    is_list: flag.arg_type.list,
                },
                "                        ",
            );
            let _ = writeln!(
                out,
                "                        if seen_flag_{fi}.is_none() {{ seen_flag_{fi} = ::std::option::Option::Some(i); }}"
            );
            out.push_str("                        i = i.saturating_add(1);\n");
            out.push_str("                        continue;\n");
        }
        out.push_str("                    }\n");
    }
    out.push_str("                    _ => {\n");
    out.push_str("                        let _ = raw_val;\n");
    emit_unknown_option(out, cmd_id, "                        ");
    out.push_str("                    }\n");
    out.push_str("                }\n");
    out.push_str("            }\n");
}

fn emit_long_flag_dispatch(out: &mut String, ctx: &LeafEmitCtx<'_>) {
    let cmd_id = ctx.cmd_id();
    if ctx.flags.is_empty() {
        emit_unknown_option(out, cmd_id, "            ");
        return;
    }

    out.push_str("            match tok_str {\n");
    for (fi, flag) in ctx.flags.iter().enumerate() {
        let long_name = flag.long.as_str();
        let _ = writeln!(out, "                {long_name:?} => {{");
        emit_flag_separate_body(out, cmd_id, (fi, flag), long_name, "                    ");
        out.push_str("                }\n");
    }
    out.push_str("                _ => {\n");
    emit_unknown_option(out, cmd_id, "                    ");
    out.push_str("                }\n");
    out.push_str("            }\n");
}

fn emit_short_flag_dispatch(out: &mut String, ctx: &LeafEmitCtx<'_>) {
    let cmd_id = ctx.cmd_id();
    let short_flags: Vec<(usize, &FlagSpec, &str)> = ctx
        .flags
        .iter()
        .enumerate()
        .filter_map(|(fi, f)| f.short.as_deref().map(|s| (fi, *f, s)))
        .collect();

    if !short_flags.is_empty() {
        out.push_str("            match tok_str {\n");
        for (fi, flag, short_name) in &short_flags {
            let _ = writeln!(out, "                {short_name:?} => {{");
            emit_flag_separate_body(out, cmd_id, (*fi, flag), short_name, "                    ");
            out.push_str("                }\n");
        }
        out.push_str("                _ => {}\n");
        out.push_str("            }\n");
    }

    let int_pos_indices: Vec<usize> = ctx
        .positionals
        .iter()
        .enumerate()
        .filter_map(|(pi, pos)| {
            if pos.arg_type.kind == ArgTypeKind::Scalar && pos.arg_type.name == "Int" {
                Some(pi)
            } else {
                None
            }
        })
        .collect();

    if !int_pos_indices.is_empty() {
        if ctx.has_non_rest_pos {
            let pat = int_pos_indices
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(" | ");
            let _ = writeln!(
                out,
                "            if ::std::matches!(pos_index, {pat}) && __wesley_is_neg_decimal(tok_str) {{"
            );
        } else {
            out.push_str("            if __wesley_is_neg_decimal(tok_str) {\n");
        }
        emit_positional_assign(out, ctx, "tok_str", "i", "                ");
        out.push_str("                i = i.saturating_add(1);\n");
        out.push_str("                continue;\n");
        out.push_str("            }\n");
    }

    emit_unknown_option(out, cmd_id, "            ");
}

fn emit_flag_separate_body(
    out: &mut String,
    cmd_id: &str,
    flag_entry: (usize, &FlagSpec),
    display_token: &str,
    indent: &str,
) {
    let (fi, flag) = flag_entry;
    let field_name = flag.name.as_str();
    if !flag.arg_type.list {
        emit_duplicate_check(out, cmd_id, field_name, fi, indent);
    }

    if is_boolean_switch(flag) {
        let _ = writeln!(
            out,
            "{indent}seen_flag_{fi} = ::std::option::Option::Some(i);"
        );
        let _ = writeln!(
            out,
            "{indent}val_flag_{fi} = ::std::option::Option::Some(true);"
        );
        let _ = writeln!(out, "{indent}i = i.saturating_add(1);");
        let _ = writeln!(out, "{indent}continue;");
        return;
    }

    let is_int = flag.arg_type.kind == ArgTypeKind::Scalar && flag.arg_type.name == "Int";
    let _ = write!(
        out,
        "{indent}let next_idx = i.saturating_add(1);\n\
         {indent}let ::std::option::Option::Some(next_tok_obj) = argv.get(next_idx) else {{\n\
         {indent}    return ::std::result::Result::Err(fail(\n\
         {indent}        CliDiagnostic::MissingValue {{\n\
         {indent}            command: {cmd_id:?},\n\
         {indent}            field: {field_name:?},\n\
         {indent}            token_index: i,\n\
         {indent}        }},\n\
         {indent}        ::std::format!(\"Missing value for {display_token} at token index {{i}}.\"),\n\
         {indent}        ::std::option::Option::Some({cmd_id:?}),\n\
         {indent}    ));\n\
         {indent}}};\n\
         {indent}let next_tok = next_tok_obj.as_str();\n\
         {indent}if __wesley_is_option_like_for_value(next_tok, {is_int}) {{\n\
         {indent}    return ::std::result::Result::Err(fail(\n\
         {indent}        CliDiagnostic::MissingValue {{\n\
         {indent}            command: {cmd_id:?},\n\
         {indent}            field: {field_name:?},\n\
         {indent}            token_index: i,\n\
         {indent}        }},\n\
         {indent}        ::std::format!(\"Missing value for {display_token} at token index {{i}}.\"),\n\
         {indent}        ::std::option::Option::Some({cmd_id:?}),\n\
         {indent}    ));\n\
         {indent}}}\n"
    );

    let target = format!("val_flag_{fi}");
    emit_value_parse_and_store(
        out,
        ValueStoreTarget {
            cmd_id,
            field_name,
            arg_type: &flag.arg_type,
            raw_expr: "next_tok",
            token_idx_expr: "next_idx",
            target_var: &target,
            is_list: flag.arg_type.list,
        },
        indent,
    );
    let _ = writeln!(
        out,
        "{indent}if seen_flag_{fi}.is_none() {{ seen_flag_{fi} = ::std::option::Option::Some(i); }}"
    );
    let _ = writeln!(out, "{indent}i = i.saturating_add(2);");
    let _ = writeln!(out, "{indent}continue;");
}

fn emit_duplicate_check(out: &mut String, cmd_id: &str, field_name: &str, fi: usize, indent: &str) {
    let _ = write!(
        out,
        "{indent}if let ::std::option::Option::Some(prev_idx) = seen_flag_{fi} {{\n\
         {indent}    return ::std::result::Result::Err(fail(\n\
         {indent}        CliDiagnostic::DuplicateOption {{\n\
         {indent}            command: {cmd_id:?},\n\
         {indent}            field: {field_name:?},\n\
         {indent}            token_index: i,\n\
         {indent}            first_token_index: prev_idx,\n\
         {indent}        }},\n\
         {indent}        ::std::format!(\"Duplicate option for {field_name} at token index {{i}}.\"),\n\
         {indent}        ::std::option::Option::Some({cmd_id:?}),\n\
         {indent}    ));\n\
         {indent}}}\n"
    );
}

fn emit_unknown_option(out: &mut String, cmd_id: &str, indent: &str) {
    let _ = write!(
        out,
        "{indent}return ::std::result::Result::Err(fail(\n\
         {indent}    CliDiagnostic::UnknownOption {{\n\
         {indent}        command: {cmd_id:?},\n\
         {indent}        token_index: i,\n\
         {indent}    }},\n\
         {indent}    ::std::format!(\"Unknown option at token index {{i}}.\"),\n\
         {indent}    ::std::option::Option::Some({cmd_id:?}),\n\
         {indent}));\n"
    );
}

fn emit_value_parse_and_store(out: &mut String, spec: ValueStoreTarget<'_>, indent: &str) {
    let ValueStoreTarget {
        cmd_id,
        field_name,
        arg_type,
        raw_expr,
        token_idx_expr,
        target_var,
        is_list,
    } = spec;
    match arg_type.kind {
        ArgTypeKind::Scalar if arg_type.name == "String" => {
            if is_list {
                let _ = writeln!(
                    out,
                    "{indent}{target_var}.push(::std::string::String::from({raw_expr}));"
                );
            } else {
                let _ = writeln!(
                    out,
                    "{indent}{target_var} = ::std::option::Option::Some(::std::string::String::from({raw_expr}));"
                );
            }
        }
        ArgTypeKind::Scalar if arg_type.name == "Int" => {
            let _ = write!(
                out,
                "{indent}let ::std::option::Option::Some(parsed_val) = __wesley_parse_i32({raw_expr}) else {{\n\
                 {indent}    return ::std::result::Result::Err(fail(\n\
                 {indent}        CliDiagnostic::InvalidType {{\n\
                 {indent}            command: {cmd_id:?},\n\
                 {indent}            field: {field_name:?},\n\
                 {indent}            token_index: {token_idx_expr},\n\
                 {indent}            expected_type: \"Int\",\n\
                 {indent}        }},\n\
                 {indent}        ::std::format!(\"Invalid Int for {field_name} at token index {{{token_idx_expr}}}.\"),\n\
                 {indent}        ::std::option::Option::Some({cmd_id:?}),\n\
                 {indent}    ));\n\
                 {indent}}};\n"
            );
            if is_list {
                let _ = writeln!(out, "{indent}{target_var}.push(parsed_val);");
            } else {
                let _ = writeln!(
                    out,
                    "{indent}{target_var} = ::std::option::Option::Some(parsed_val);"
                );
            }
        }
        ArgTypeKind::Enum => {
            let enum_name = arg_type.name.as_str();
            let _ = write!(
                out,
                "{indent}let ::std::option::Option::Some(parsed_val) = {enum_name}::parse({raw_expr}) else {{\n\
                 {indent}    return ::std::result::Result::Err(fail(\n\
                 {indent}        CliDiagnostic::InvalidType {{\n\
                 {indent}            command: {cmd_id:?},\n\
                 {indent}            field: {field_name:?},\n\
                 {indent}            token_index: {token_idx_expr},\n\
                 {indent}            expected_type: {enum_name:?},\n\
                 {indent}        }},\n\
                 {indent}        ::std::format!(\"Invalid {enum_name} for {field_name} at token index {{{token_idx_expr}}}.\"),\n\
                 {indent}        ::std::option::Option::Some({cmd_id:?}),\n\
                 {indent}    ));\n\
                 {indent}}};\n"
            );
            if is_list {
                let _ = writeln!(out, "{indent}{target_var}.push(parsed_val);");
            } else {
                let _ = writeln!(
                    out,
                    "{indent}{target_var} = ::std::option::Option::Some(parsed_val);"
                );
            }
        }
        ArgTypeKind::Scalar => {
            let exp = arg_type.name.as_str();
            let _ = write!(
                out,
                "{indent}return ::std::result::Result::Err(fail(\n\
                 {indent}    CliDiagnostic::InvalidType {{\n\
                 {indent}        command: {cmd_id:?},\n\
                 {indent}        field: {field_name:?},\n\
                 {indent}        token_index: {token_idx_expr},\n\
                 {indent}        expected_type: {exp:?},\n\
                 {indent}    }},\n\
                 {indent}    ::std::format!(\"Invalid {exp} for {field_name} at token index {{{token_idx_expr}}}.\"),\n\
                 {indent}    ::std::option::Option::Some({cmd_id:?}),\n\
                 {indent}));\n"
            );
        }
    }
}

fn emit_post_scan_checks_and_build(out: &mut String, ctx: &LeafEmitCtx<'_>) -> Result<(), Error> {
    let cmd = ctx.cmd;
    let cmd_id = ctx.cmd_id();

    // Map field name -> seen variable for exclusive-group checks.
    let mut seen_vars: BTreeMap<&str, String> = BTreeMap::new();
    for (pi, pos) in ctx.positionals.iter().enumerate() {
        if pos.arg_type.list || ctx.exclusive_members.contains(pos.name.as_str()) {
            seen_vars.insert(pos.name.as_str(), format!("seen_pos_{pi}"));
        }
    }
    for (fi, flag) in ctx.flags.iter().enumerate() {
        seen_vars.insert(flag.name.as_str(), format!("seen_flag_{fi}"));
    }

    // 1. Exclusive groups (ascending group name).
    let mut sorted_groups: Vec<_> = cmd.exclusive_groups.iter().collect();
    sorted_groups.sort_by(|a, b| a.group.cmp(&b.group));
    for grp in sorted_groups {
        let group_name = grp.group.as_str();
        out.push_str("    {\n");
        out.push_str(
            "        let mut supplied: ::std::vec::Vec<(&'static str, usize)> = ::std::vec::Vec::new();\n",
        );
        for member in &grp.members {
            if let Some(var) = seen_vars.get(member.as_str()) {
                let _ = writeln!(
                    out,
                    "        if let ::std::option::Option::Some(ti) = {var} {{ supplied.push(({member:?}, ti)); }}"
                );
            }
        }
        let _ = write!(
            out,
            "        if supplied.len() >= 2 {{\n\
             \x20           supplied.sort_by_key(|&(_, ti)| ti);\n\
             \x20           let conflict_index = supplied.get(1).map_or(0, |&(_, ti)| ti);\n\
             \x20           let fields: ::std::vec::Vec<&'static str> = supplied.into_iter().map(|(name, _)| name).collect();\n\
             \x20           return ::std::result::Result::Err(fail(\n\
             \x20               CliDiagnostic::MutuallyExclusive {{\n\
             \x20                   command: {cmd_id:?},\n\
             \x20                   group: {group_name:?},\n\
             \x20                   fields,\n\
             \x20                   token_index: conflict_index,\n\
             \x20               }},\n\
             \x20               ::std::string::String::from(\"Mutually exclusive options in group {group_name}.\"),\n\
             \x20               ::std::option::Option::Some({cmd_id:?}),\n\
             \x20           ));\n\
             \x20       }}\n\
             \x20   }}\n"
        );
    }

    // 2. Missing required positionals (in index order).
    for (pi, pos) in ctx.positionals.iter().enumerate() {
        if pos.arg_type.required {
            let field_name = pos.name.as_str();
            if pos.arg_type.list {
                let _ = write!(
                    out,
                    "    if seen_pos_{pi}.is_none() {{\n\
                     \x20       return ::std::result::Result::Err(fail(\n\
                     \x20           CliDiagnostic::MissingRequired {{\n\
                     \x20               command: {cmd_id:?},\n\
                     \x20               field: {field_name:?},\n\
                     \x20           }},\n\
                     \x20           ::std::string::String::from(\"Missing required argument {field_name}.\"),\n\
                     \x20           ::std::option::Option::Some({cmd_id:?}),\n\
                     \x20       ));\n\
                     \x20   }}\n"
                );
            } else {
                let _ = write!(
                    out,
                    "    let ::std::option::Option::Some(final_pos_{pi}) = val_pos_{pi} else {{\n\
                     \x20       return ::std::result::Result::Err(fail(\n\
                     \x20           CliDiagnostic::MissingRequired {{\n\
                     \x20               command: {cmd_id:?},\n\
                     \x20               field: {field_name:?},\n\
                     \x20           }},\n\
                     \x20           ::std::string::String::from(\"Missing required argument {field_name}.\"),\n\
                     \x20           ::std::option::Option::Some({cmd_id:?}),\n\
                     \x20       ));\n\
                     \x20   }};\n"
                );
            }
        }
    }

    // 3. Missing required flags without defaults (ascending long name).
    for (fi, flag) in ctx.flags.iter().enumerate() {
        if flag.arg_type.required && flag.default.is_none() {
            let field_name = flag.name.as_str();
            let long_name = flag.long.as_str();
            if flag.arg_type.list {
                let _ = write!(
                    out,
                    "    if seen_flag_{fi}.is_none() {{\n\
                     \x20       return ::std::result::Result::Err(fail(\n\
                     \x20           CliDiagnostic::MissingRequired {{\n\
                     \x20               command: {cmd_id:?},\n\
                     \x20               field: {field_name:?},\n\
                     \x20           }},\n\
                     \x20           ::std::string::String::from(\"Missing required option {long_name}.\"),\n\
                     \x20           ::std::option::Option::Some({cmd_id:?}),\n\
                     \x20       ));\n\
                     \x20   }}\n"
                );
            } else {
                let _ = write!(
                    out,
                    "    let ::std::option::Option::Some(final_flag_{fi}) = val_flag_{fi} else {{\n\
                     \x20       return ::std::result::Result::Err(fail(\n\
                     \x20           CliDiagnostic::MissingRequired {{\n\
                     \x20               command: {cmd_id:?},\n\
                     \x20               field: {field_name:?},\n\
                     \x20           }},\n\
                     \x20           ::std::string::String::from(\"Missing required option {long_name}.\"),\n\
                     \x20           ::std::option::Option::Some({cmd_id:?}),\n\
                     \x20       ));\n\
                     \x20   }};\n"
                );
            }
        }
    }

    // 4. Construct typed Args struct and wrap in CliAction::Command(CliArgs::...).
    let variant = types_emit::command_id_to_variant(&cmd.id)?;
    let _ = writeln!(
        out,
        "    ::std::result::Result::Ok(CliAction::Command(CliArgs::{variant}({} {{",
        cmd.args_type
    );

    for (pi, pos) in ctx.positionals.iter().enumerate() {
        let field_ident = types_emit::to_field_ident(&pos.name)?;
        let expr = if pos.arg_type.list {
            if pos.arg_type.required {
                format!("val_pos_{pi}")
            } else {
                format!(
                    "if seen_pos_{pi}.is_some() {{ ::std::option::Option::Some(val_pos_{pi}) }} else {{ ::std::option::Option::None }}"
                )
            }
        } else if pos.arg_type.required {
            format!("final_pos_{pi}")
        } else {
            format!("val_pos_{pi}")
        };
        let _ = writeln!(out, "        {field_ident}: {expr},");
    }

    for (fi, flag) in ctx.flags.iter().enumerate() {
        let field_ident = types_emit::to_field_ident(&flag.name)?;
        let expr = if flag.arg_type.list {
            if flag.arg_type.required {
                format!("val_flag_{fi}")
            } else {
                format!(
                    "if seen_flag_{fi}.is_some() {{ ::std::option::Option::Some(val_flag_{fi}) }} else {{ ::std::option::Option::None }}"
                )
            }
        } else if flag.arg_type.required {
            if let Some(def) = &flag.default {
                let def_expr = format_default_expr(&flag.arg_type, def)?;
                format!("val_flag_{fi}.unwrap_or_else(|| {def_expr})")
            } else {
                format!("final_flag_{fi}")
            }
        } else if let Some(def) = &flag.default {
            let def_expr = format_default_expr(&flag.arg_type, def)?;
            format!("val_flag_{fi}.or_else(|| ::std::option::Option::Some({def_expr}))")
        } else {
            format!("val_flag_{fi}")
        };
        let _ = writeln!(out, "        {field_ident}: {expr},");
    }

    out.push_str("    })))");
    out.push('\n');
    Ok(())
}

fn format_default_expr(arg_type: &ArgType, default: &FlagDefault) -> Result<String, Error> {
    match (&arg_type.kind, default) {
        (ArgTypeKind::Enum, FlagDefault::String(raw)) => {
            let variant = types_emit::to_pascal_ident(raw)?;
            Ok(format!("{}::{variant}", arg_type.name))
        }
        (ArgTypeKind::Scalar, FlagDefault::String(s)) => {
            Ok(format!("::std::string::String::from({s:?})"))
        }
        (ArgTypeKind::Scalar, FlagDefault::Int(n)) => Ok(format!("{n}_i32")),
        (ArgTypeKind::Scalar, FlagDefault::Boolean(b)) => Ok(b.to_string()),
        _ => Err(Error::InvalidIdentifier {
            name: arg_type.name.clone(),
            reason: "mismatched flag default value type",
        }),
    }
}

fn is_boolean_switch(flag: &FlagSpec) -> bool {
    flag.arg_type.kind == ArgTypeKind::Scalar
        && flag.arg_type.name == "Boolean"
        && !flag.arg_type.list
}

fn emit_parse_cli_dispatch(out: &mut String, commands: &[CommandSpec]) {
    out.push_str(
        "pub fn parse_cli(argv: &[::std::string::String]) -> ParseResult {\n\
         \x20   match resolve_entry(argv) {\n\
         \x20       ::std::result::Result::Err(err) => ::std::result::Result::Err(err),\n\
         \x20       ::std::result::Result::Ok(ResolvedEntry::Control(action)) => {\n\
         \x20           ::std::result::Result::Ok(action)\n\
         \x20       }\n\
         \x20       ::std::result::Result::Ok(ResolvedEntry::Leaf {\n\
         \x20           command_id,\n\
         \x20           rest_index,\n\
         \x20       }) => match command_id {\n",
    );
    for (cmd_idx, cmd) in commands.iter().enumerate() {
        let cmd_id = cmd.id.as_str();
        let _ = writeln!(
            out,
            "            {cmd_id:?} => __wesley_parse_cmd_{cmd_idx}(argv, rest_index),"
        );
    }
    out.push_str(
        "            _ => ::std::result::Result::Err(fail(\n\
         \x20               CliDiagnostic::UnknownCommand {\n\
         \x20                   command_prefix: \"\",\n\
         \x20                   token_index: rest_index,\n\
         \x20               },\n\
         \x20               ::std::string::String::from(\"Unknown command.\"),\n\
         \x20               ::std::option::Option::None,\n\
         \x20           )),\n\
         \x20       },\n\
         \x20   }\n\
         }\n\n",
    );
}

const PARSER_RUNTIME_PREFIX_RS: &str = r#"#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedEntry {
    Control(CliAction),
    Leaf {
        command_id: &'static str,
        rest_index: usize,
    },
}

fn fail(
    diagnostic: CliDiagnostic,
    message: ::std::string::String,
    usage_node: ::std::option::Option<&str>,
) -> CliError {
    CliError {
        diagnostic,
        message,
        usage: render_usage(usage_node),
    }
}

pub fn resolve_entry(
    argv: &[::std::string::String],
) -> ::std::result::Result<ResolvedEntry, CliError> {
"#;

const PARSER_RESOLVE_ENTRY_BODY_RS: &str = r#"    for (idx, tok) in argv.iter().enumerate() {
        if tok.contains('\0') {
            return ::std::result::Result::Err(fail(
                CliDiagnostic::InvalidToken { token_index: idx },
                ::std::format!("Invalid token at index {idx}."),
                ::std::option::Option::None,
            ));
        }
    }

    if argv.is_empty() {
        return ::std::result::Result::Err(fail(
            CliDiagnostic::MissingCommand { command_prefix: "" },
            ::std::string::String::from("Missing command."),
            ::std::option::Option::None,
        ));
    }

    let mut node = &COMMAND_TREE;
    let mut idx: usize = 0;
    let leaf_id: &'static str = loop {
        let (prefix, children) = match node {
            CommandNode::Branch { prefix, children } => (*prefix, *children),
            CommandNode::Leaf(id) => break *id,
        };
        let usage_node = if prefix.is_empty() {
            ::std::option::Option::None
        } else {
            ::std::option::Option::Some(prefix)
        };
        let ::std::option::Option::Some(tok) = argv.get(idx) else {
            let msg = if prefix.is_empty() {
                ::std::string::String::from("Missing command.")
            } else {
                ::std::format!("Missing subcommand for {prefix}.")
            };
            return ::std::result::Result::Err(fail(
                CliDiagnostic::MissingCommand {
                    command_prefix: prefix,
                },
                msg,
                usage_node,
            ));
        };
        let tok_str = tok.as_str();
        if tok_str == "--help" || tok_str == "-h" {
            if idx.saturating_add(1) == argv.len() {
                return ::std::result::Result::Ok(ResolvedEntry::Control(CliAction::Help {
                    command: usage_node,
                    text: render_usage(usage_node),
                }));
            }
            return ::std::result::Result::Err(fail(
                CliDiagnostic::UnexpectedControl {
                    command: ::std::option::Option::None,
                    command_prefix: ::std::option::Option::Some(prefix),
                    token_index: idx,
                },
                ::std::format!("Unexpected control token at index {idx}."),
                usage_node,
            ));
        }
        if tok_str == "--version" {
            if idx == 0 && argv.len() == 1 {
                return ::std::result::Result::Ok(ResolvedEntry::Control(CliAction::Version {
                    version: VERSION,
                }));
            }
            return ::std::result::Result::Err(fail(
                CliDiagnostic::UnexpectedControl {
                    command: ::std::option::Option::None,
                    command_prefix: ::std::option::Option::Some(prefix),
                    token_index: idx,
                },
                ::std::format!("Unexpected control token at index {idx}."),
                usage_node,
            ));
        }
        let next = children
            .binary_search_by_key(&tok_str, |&(seg, _)| seg)
            .ok()
            .and_then(|pos| children.get(pos))
            .map(|(_, child)| child);
        let ::std::option::Option::Some(child) = next else {
            return ::std::result::Result::Err(fail(
                CliDiagnostic::UnknownCommand {
                    command_prefix: prefix,
                    token_index: idx,
                },
                ::std::format!("Unknown command at token index {idx}."),
                usage_node,
            ));
        };
        idx = idx.saturating_add(1);
        node = child;
    };

    let leaf_usage = ::std::option::Option::Some(leaf_id);
    if idx.saturating_add(1) == argv.len() {
        if let ::std::option::Option::Some(sole) = argv.get(idx) {
            if sole.as_str() == "--help" || sole.as_str() == "-h" {
                return ::std::result::Result::Ok(ResolvedEntry::Control(CliAction::Help {
                    command: leaf_usage,
                    text: render_usage(leaf_usage),
                }));
            }
        }
    }

    ::std::result::Result::Ok(ResolvedEntry::Leaf {
        command_id: leaf_id,
        rest_index: idx,
    })
}

"#;

const LEAF_SCANNER_HELPERS_RS: &str = r#"fn __wesley_is_neg_decimal(raw: &str) -> bool {
    let ::std::option::Option::Some(rest) = raw.strip_prefix('-') else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

fn __wesley_is_option_like_for_value(next_tok: &str, is_int: bool) -> bool {
    if !next_tok.starts_with('-') {
        return false;
    }
    if next_tok == "-" {
        return false;
    }
    if is_int && __wesley_is_neg_decimal(next_tok) {
        return false;
    }
    true
}

fn __wesley_parse_i32(raw: &str) -> ::std::option::Option<i32> {
    if raw == "0" {
        return ::std::option::Option::Some(0);
    }
    let digits = raw.strip_prefix('-').unwrap_or(raw);
    let mut bytes = digits.bytes();
    let ::std::option::Option::Some(first) = bytes.next() else {
        return ::std::option::Option::None;
    };
    if !(b'1'..=b'9').contains(&first) || !bytes.all(|b| b.is_ascii_digit()) {
        return ::std::option::Option::None;
    }
    raw.parse::<i32>().ok()
}

"#;

const PARSE_CLI_OS_RS: &str = r#"pub fn parse_cli_os(argv: &[::std::ffi::OsString]) -> ParseResult {
    let mut decoded = ::std::vec::Vec::with_capacity(argv.len());
    for (idx, raw) in argv.iter().enumerate() {
        match raw.to_str() {
            ::std::option::Option::Some(valid) if !valid.contains('\0') => {
                decoded.push(::std::string::String::from(valid));
            }
            _ => {
                return ::std::result::Result::Err(fail(
                    CliDiagnostic::InvalidToken { token_index: idx },
                    ::std::format!("Invalid token at index {idx}."),
                    ::std::option::Option::None,
                ));
            }
        }
    }
    parse_cli(&decoded)
}
"#;
