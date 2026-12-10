//! Demonstration only, never to be merged: uses a standard library function
//! that Rust 1.88 does not have, to show the "Minimum supported Rust" job
//! failing (`flyingrobots/wesley-cli#23`).

use std::time::Duration;

#[test]
fn one_minute_is_sixty_seconds() {
    assert_eq!(Duration::from_mins(1), Duration::from_secs(60));
}
