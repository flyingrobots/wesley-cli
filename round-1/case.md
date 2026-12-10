<!-- case-input-sha256: 5aec003c7b00269fb95bdaa888a79b936cbe557150f7c2d96d658d3fca43ad13 -->

# Case bs-wesley-cli-pr19-r1

Decision: READY.

## Case header

```json
{
  "acceptance_criteria": [
    "Every factual claim the change adds (crate names, versions, release status, what each crate contains, which language targets exist) is true at the head or framed as planned.",
    "Linked targets exist.",
    "Nothing on the default branch breaks: builds, tests, lint and docs checks."
  ],
  "audience": "The maintainer deciding whether to merge; readers of the crates.io pages and READMEs.",
  "authorized_actions": [
    "read files and git history",
    "read-only gh and crates.io API queries",
    "write case files in write_directory"
  ],
  "authorized_tools": [
    "git (read-only)",
    "gh (read-only)",
    "curl to crates.io API (read-only)",
    "file reads"
  ],
  "budget": "About 20 minutes of source inspection; stop when the decision is supported.",
  "capabilities": "Fresh subagent context, read access to the checkout and network; no isolation beyond that.",
  "case_id": "bs-wesley-cli-pr19-r1",
  "evidence_locations": [
    "~/git/wesley-cli",
    "https://github.com/flyingrobots/wesley-cli/pull/19"
  ],
  "execution": "Triage: source inspection only; no builds or tests.",
  "phase": "initial inquiry (Holmes, triage)",
  "plain": true,
  "prior_case": "NONE",
  "requested_decision": "Is this pull request ready to merge: are its documentation claims accurate against the repositories and crates.io, and does it leave the default branch working?",
  "review_basis": "FULL",
  "review_series": "github:flyingrobots/wesley-cli/pull/19",
  "round": 1,
  "scope": "All changes in base..head (Cargo.toml, Cargo.lock, README.md, CHANGELOG.md, crates/wesley-cli/tests/readme_packages.rs), checked against the workspace and crates.io state",
  "sealed_basis": {
    "base": "a535c73d4cfb91b330f66fca65e91cba0b64372e",
    "checkout": "~/git/wesley-cli",
    "head": "98cbdcc8a99f2c797f24201b15ddb75dc56b6141",
    "note": "Review the commit range base..head; do not modify the checkout.",
    "repository": "flyingrobots/wesley-cli"
  },
  "separation": "Fresh context with no access to front-office reasoning or prior review comments; the front office authored the change under review.",
  "target": "flyingrobots/wesley-cli PR #19: rename package wesley-cli-family to wesley-cli; README crate note; README test",
  "tier": "triage",
  "write_directory": "$TMPDIR/…"
}
```

## Findings reckoning

- CRITICAL: 0
- HIGH: 0
- MODERATE: 0
- LOW: 2
- INFORMATIONAL: 1
- UNKNOWN: 0

## Why READY is withheld

```json
[]
```

## Findings

```json
[
  {
    "basis": [
      "SOURCE",
      "REPORTED"
    ],
    "disposition": "FOLLOW_UP",
    "id": "F-1",
    "mechanism": "README sends readers to wesley-bin, which is not yet on crates.io; nothing says how to obtain it before its release.",
    "notes": "Holmes H-F-1. The link resolves to the crate on GitHub; no false statement. Resolved naturally when wesley-bin publishes.",
    "severity": "LOW",
    "sources": [
      "repo:README.md#L3-L7@98cbdcc8a99f2c797f24201b15ddb75dc56b6141"
    ],
    "status": "CONFIRMED"
  },
  {
    "basis": [
      "SOURCE"
    ],
    "disposition": "FOLLOW_UP",
    "id": "F-2",
    "mechanism": "The wesley-cli package description and crate doc comment still say 'External CLI semantic compiler family', which overstates a crate that only carries identifiers.",
    "notes": "Holmes H-F-2. Pre-existing wording made more visible by the rename. Fix with the crates.io publish preparation.",
    "severity": "LOW",
    "sources": [
      "repo:crates/wesley-cli/Cargo.toml#L8@98cbdcc8a99f2c797f24201b15ddb75dc56b6141",
      "repo:crates/wesley-cli/src/lib.rs#L1@98cbdcc8a99f2c797f24201b15ddb75dc56b6141"
    ],
    "status": "CONFIRMED"
  },
  {
    "basis": [
      "SOURCE"
    ],
    "disposition": "ACCEPTED",
    "id": "F-3",
    "mechanism": "The renamed package shares its name with the existing crates.io crate and does not set publish = false.",
    "notes": "Holmes H-F-3 (raised as hypothesis). Accepted: publishing under wesley-cli is the intended plan; nothing in this PR publishes.",
    "severity": "INFORMATIONAL",
    "sources": [
      "repo:crates/wesley-cli/Cargo.toml#L1-L8@98cbdcc8a99f2c797f24201b15ddb75dc56b6141"
    ],
    "status": "CONFIRMED"
  }
]
```

## Rulings

```json
[
  {
    "finding": "F-3",
    "id": "RU-1",
    "ruling": "CONFIRMED as fact, ACCEPTED: the shared name is intended (maintainer decision)."
  }
]
```

## Path to READY

```json
[]
```

## Batched follow-ups

```json
[
  "F-1",
  "F-2"
]
```

## Probe triage

```json
[]
```

## Coverage matrix

```json
[]
```

## Notes

```json
"Triage tier. Holmes only, fresh context, source inspection. Front office performed the decision check as SEQUENTIAL_SELF_CHECK and authored the change under review."
```

Valid only for the recorded artifacts, environment, and examined scope. Reassess affected claims when these change.
