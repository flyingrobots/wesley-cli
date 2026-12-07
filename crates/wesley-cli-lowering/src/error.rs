//! Typed errors for Wesley L1 IR to `wesley.cli.canon/v1` semantic lowering.

use thiserror::Error;
use wesley_cli_canon::CanonError;

/// Errors returned while lowering [`wesley_ir::WesleyIR`] into
/// [`wesley_cli_canon::CanonV1`] under `cli/v1`.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoweringError {
    /// Lowering is not yet implemented.
    #[error("lowering is not yet implemented")]
    NotImplemented,

    /// The schema is missing the required `@cliTool` schema-level directive.
    #[error("missing required schema-level `@cliTool` directive")]
    MissingCliTool,

    /// An unknown directive was applied to an admitted CLI schema, type, or field.
    #[error("unknown directive `@{directive}` on {site}")]
    UnknownDirective {
        /// Directive name without `@`.
        directive: String,
        /// Site description (e.g., `schema`, `command InstallArgs`, `field InstallArgs.root`).
        site: String,
    },

    /// A `cli/v1` directive was applied to a disallowed GraphQL kind or site.
    #[error("invalid target for `@{directive}` on {site}: {detail}")]
    InvalidDirectiveTarget {
        /// Directive name without `@`.
        directive: String,
        /// Site where the directive appeared.
        site: String,
        /// Explanation of the expected target.
        detail: String,
    },

    /// A `cli/v1` directive declaration in `directiveDefinitions` violates `cli/v1`.
    #[error("invalid directive definition `@{directive}`: {detail}")]
    InvalidDirectiveDefinition {
        /// Directive name without `@`.
        directive: String,
        /// What violated the `cli/v1` profile.
        detail: String,
    },

    /// A directive application has missing, unknown, or ill-typed arguments.
    #[error("invalid arguments for `@{directive}` on {site}: {detail}")]
    InvalidDirectiveArgument {
        /// Directive name without `@`.
        directive: String,
        /// Site where the directive appeared.
        site: String,
        /// Argument failure detail.
        detail: String,
    },

    /// A command input field has neither `@pos` nor `@flag`.
    #[error("command field `{field}` must have `@pos` or `@flag`")]
    MissingBinding {
        /// Qualified `Type.field` name.
        field: String,
    },

    /// A command input field has both `@pos` and `@flag`.
    #[error("command field `{field}` cannot have both `@pos` and `@flag`")]
    ConflictingBindings {
        /// Qualified `Type.field` name.
        field: String,
    },

    /// A field or result type is not admitted by `cli/v1`.
    #[error("unsupported type `{type_name}` at `{site}`: {detail}")]
    UnsupportedType {
        /// Referenced GraphQL type name.
        type_name: String,
        /// Qualified site name.
        site: String,
        /// Reason the type is not admitted.
        detail: String,
    },

    /// A field default value violates `cli/v1` rules.
    #[error("invalid default on `{field}`: {detail}")]
    InvalidDefault {
        /// Qualified `Type.field` name.
        field: String,
        /// Explanation of the default violation.
        detail: String,
    },

    /// A command's `emits` list references an unknown or non-`@cliResult` type.
    #[error("command `{command}` emits unknown or non-`@cliResult` type `{target}`")]
    UnresolvedResultType {
        /// Command ID or `INPUT_OBJECT` name.
        command: String,
        /// Referenced GraphQL object type name.
        target: String,
    },

    /// Downstream `wesley-cli-canon` validation failed.
    #[error("canon validation failed: {0}")]
    Canon(#[from] CanonError),
}
