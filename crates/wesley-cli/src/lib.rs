//! The `wesley.cli.canon/v1` format identifier and the `cli/v1` profile
//! identifier of the Wesley CLI extension (RFC 0001).

/// Supported canonical CLI IR format identifier.
pub const CANON_FORMAT_V1: &str = "wesley.cli.canon/v1";

/// Supported CLI semantic profile identifier.
pub const CLI_PROFILE_V1: &str = "cli/v1";

#[cfg(test)]
mod tests {
    use super::{CANON_FORMAT_V1, CLI_PROFILE_V1};

    #[test]
    fn constants_match_rfc_0001() {
        assert_eq!(CANON_FORMAT_V1, "wesley.cli.canon/v1");
        assert_eq!(CLI_PROFILE_V1, "cli/v1");
    }
}
