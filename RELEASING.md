# Releasing

Releases publish all 11 workspace crates through `.github/workflows/publish.yml`
using crates.io Trusted Publishing (GitHub OIDC). `0.0.1` is published manually
first so each crate exists on crates.io before Trusted Publishing is configured.

## One-time setup

1. In `graphrpc/morandi` GitHub settings, create the `crates-io` environment with
   required reviewers and deployment branches restricted to `main`.
2. Publish `0.0.1` manually (`cargo +1.100.1 publish --workspace`) so all 11
   crates exist.
3. On crates.io, open **Settings -> Trusted Publishing** for each of these 11
   crates and add a GitHub publisher with the same settings:
   - `graphql-http-proto`, `morandi`, `morandi-cli`, `morandi-client`,
     `morandi-codegen`, `morandi-compiler`, `morandi-lexer`, `morandi-parser`,
     `morandi-proto`, `morandi-reactor`, `morandi-resolver`
   - **Repository owner:** `graphrpc`
   - **Repository name:** `morandi`
   - **Workflow filename:** `publish.yml`
   - **Environment name:** `crates-io`
4. Once Trusted Publishing is configured on all 11 crates, enable Trusted
   Publishing only (disable API-token publishing) on each crate.

## Cutting a release

1. Bump `[workspace.package].version` and internal workspace dependency versions
   in `Cargo.toml`, add a non-empty `## [X.Y.Z]` section to `CHANGELOG.md`, and
   merge to `main`.
2. Wait for the `CI` and `Miri` push workflows on `main` to finish green at the
   release commit (`macos` and `windows` do not block releases).
3. Run the **Publish** workflow manually from `main` with `version` (`X.Y.Z`) and
   the full 40-character `commit` SHA, then approve the `crates-io` environment
   prompt after `verify` passes. No Git tags or GitHub Releases are created.
4. If publishing stops partway through, re-run the workflow for the same
   `version` and `commit`: crates already published by OIDC for that commit are
   skipped automatically.
