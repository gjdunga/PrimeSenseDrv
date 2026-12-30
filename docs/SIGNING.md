# Signing — OSSign

Date: 2026-12-30. Source: https://ossign.org, https://github.com/ossign/ossign,
https://github.com/ossign/actions.

## What OSSign gives

Free trusted code signing for qualifying open source projects, under OSSign's
certificate, wired into the project's build pipeline. Signing is done through
the `ossign` CLI / `ossign/ossign-action`, with the key held at OSSign (keyless
OIDC flow) or via dispatch (`ossign/actions/workflow/dispatch`,
`trusted-dispatch`). Signing requests need manual approval.

EV certificates and attestation signing are offered for select projects on
request — contact OSSign.

## Qualification criteria (from ossign.org)

1. **Open Source License** — the majority of the project is under an
   OSI-approved license; all code in the final release is public.
   - Ours: GPL-3.0-or-later, whole project. ✅
2. **Active Project** — actively maintained, demonstrable user base, and an
   **absolute minimum of 6 months of activity** on the account/organization
   and project.
   - Ours: repository created 2026-12-30. ❌ until 2027-06-30, and needs
     visible activity and users.
3. **Public Automation** — a public build pipeline where the full build is
   verifiable and the source for each build is directly linked to the release
   binaries. The pipeline must include code quality checks.
   - Ours: add GitHub Actions (M0.5): build, `cargo test`, `cargo clippy`,
     `cargo fmt --check`, pinned Rust toolchain, release on tag, checksums and
     link back to the commit. ❌ to build.
4. **Not primarily commercial** — commercial open source is considered, but
   contact OSSign first.
   - Ours: free software; DunganSoft Technologies is the author. Contact
     OSSign if they ask.
5. **Not political or controversial** — a depth-sensor driver/toolkit is
   neutral. ✅

## Status

The ossign.org page says applications are **suspended** (high workload and
backlog) and ask to check back in a few weeks.

## Plan

- Build the CI pipeline and project history first (M0.5 onward).
- Apply when OSSign reopens and the 6-month rule is met.
- Until then: development builds are unsigned or test-signed; do not ship
  "signed by OSSign" claims.
- Driver/catalog signing (WinUSB INF catalog, any kernel driver) is separate
  from PE signing; ask OSSign whether EV/attestation covers it.
