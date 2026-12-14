//! Emit dependency-free Rust command-tree resolution, control actions, and usage rendering.
//!
//! This module owns generating the `std`-only Rust parser module built on top of
//! `types_emit::emit_domain_types` and `usage_emit::emit_render_usage`.

use crate::{Error, types_emit, usage_emit};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use wesley_cli_canon::{CanonV1, fingerprint_v1};

enum TreeNode<'a> {
    Branch {
        prefix: String,
        children: BTreeMap<&'a str, TreeNode<'a>>,
    },
    Leaf(&'a str),
}

/// Emit a `std`-only Rust parser module containing domain types, usage rendering,
/// static command-tree resolution, token validation, and standalone control actions.
pub(crate) fn emit_parser_module(canon: &CanonV1) -> Result<String, Error> {
    let fingerprint = fingerprint_v1(canon)?;
    let mut out = types_emit::emit_domain_types(canon)?;

    out.push('\n');
    let _ = writeln!(out, "pub const TOOL: &str = {:?};", canon.tool.name);
    let _ = writeln!(out, "pub const VERSION: &str = {:?};", canon.tool.version);
    let _ = writeln!(out, "pub const FINGERPRINT: &str = {fingerprint:?};\n");

    usage_emit::emit_render_usage(&mut out, canon);
    out.push_str(PARSER_RUNTIME_PREFIX_RS);
    emit_command_tree(&mut out, canon);
    out.push_str(PARSER_RUNTIME_BODY_RS);

    Ok(out)
}

fn emit_command_tree(out: &mut String, canon: &CanonV1) {
    let mut root_children: BTreeMap<&str, TreeNode<'_>> = BTreeMap::new();
    for cmd in &canon.commands {
        insert_tree_path(&mut root_children, "", &cmd.path, cmd.id.as_str());
    }

    out.push_str(
        "enum CommandNode {\n\
         \x20   Branch {\n\
         \x20       prefix: &'static str,\n\
         \x20       children: &'static [(&'static str, CommandNode)],\n\
         \x20   },\n\
         \x20   Leaf(&'static str),\n\
         }\n\n\
         const COMMAND_TREE: CommandNode = ",
    );
    write_tree_node(
        out,
        &TreeNode::Branch {
            prefix: String::new(),
            children: root_children,
        },
        0,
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

const PARSER_RUNTIME_BODY_RS: &str = r#"    for (idx, tok) in argv.iter().enumerate() {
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

    let mut scan_idx = idx;
    while let ::std::option::Option::Some(tok) = argv.get(scan_idx) {
        let tok_str = tok.as_str();
        if tok_str == "--" {
            break;
        }
        if tok_str == "--help" || tok_str == "-h" || tok_str == "--version" {
            return ::std::result::Result::Err(fail(
                CliDiagnostic::UnexpectedControl {
                    command: leaf_usage,
                    command_prefix: ::std::option::Option::None,
                    token_index: scan_idx,
                },
                ::std::format!("Unexpected control token at index {scan_idx}."),
                leaf_usage,
            ));
        }
        scan_idx = scan_idx.saturating_add(1);
    }

    ::std::result::Result::Ok(ResolvedEntry::Leaf {
        command_id: leaf_id,
        rest_index: idx,
    })
}

pub fn parse_cli(argv: &[::std::string::String]) -> ParseResult {
    match resolve_entry(argv) {
        ::std::result::Result::Err(err) => ::std::result::Result::Err(err),
        ::std::result::Result::Ok(ResolvedEntry::Control(action)) => {
            ::std::result::Result::Ok(action)
        }
        ::std::result::Result::Ok(ResolvedEntry::Leaf {
            command_id,
            rest_index,
        }) => ::std::result::Result::Err(fail(
            CliDiagnostic::UnexpectedPositional {
                command: command_id,
                token_index: rest_index,
            },
            ::std::format!("Leaf argument parsing for {command_id} is not yet implemented."),
            ::std::option::Option::Some(command_id),
        )),
    }
}

pub fn parse_cli_os(argv: &[::std::ffi::OsString]) -> ParseResult {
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
