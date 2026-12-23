---
type: tech
applies:
  - "contracts/**"
updated: 2026-11-29
---

# `contracts/`

```text
contracts/
├── spec-json.schema.json           # v1 (F2)
├── exit-codes.json                 # v1 (F2), with exit-codes.schema.json
├── fixtures/spec-json/<query>/{valid,invalid}/*.json
└── schema.rs                       # JSON Schema subset validator, included by the tests
```

`cargo test -p vibe --test contracts` validates schemas, goldens and exit codes.

`payload`, `marker` and `provider-manifest` schemas arrive with their
tools' rows.

Additivity rule: a contract changes only by adding optional fields within a
major version. Readers ignore unknown fields. A breaking change bumps the
major and ships behind a new `v`; `doctor` warns when an installed component's
major differs from what this build emits or expects.
