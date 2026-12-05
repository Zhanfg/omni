# OMNI

Local-first multimodal REST runtime and stdio MCP adapter.
Early alpha: OpenAI Codex App Server adapter; Grok planned. No hosted service,
cookie extraction, API-key fallback, or telemetry. Codex owns account login.
Generation is experimental until tested with a real subscription on a user's device.

## Build
Install stable Rust, then `cargo build --release`. Install the official Codex CLI separately.
Run `omni login openai` on your **local** device, never on a shared VPS.
`omni status` and `omni quota` query the official local client.

## REST
Set OMNI_LOCAL_TOKEN to a securely generated random secret (32+ characters) in your local environment.
Run `omni serve`. All routes require the local Bearer token. Only 127.0.0.1:18360 is bound; browser Origin headers are denied.
Endpoints: /health, /v1/providers, /v1/auth/status, /v1/quota, POST /v1/images/generations, /v1/assets/{id}.
Image request: {"provider":"openai","billing_mode":"subscription","prompt":"A small blue flower"}.
Response contains a local asset path and ID. Generation is synchronous in this alpha.

## MCP
{"mcpServers":{"omni":{"command":"omni","args":["mcp"]}}}
Stdio only in alpha. MCP returns local paths and metadata. Not a remote connector.

## Distribution
Proposed package @omni-runtime/cli (scope ownership unverified).
GitHub Actions compiles, tests and packages native binaries in a public prerelease. No Actions artifact storage is required. The manual publishing workflow verifies the source revision and successful build before npm publishing.
No npm publishing until the owner authorizes the package and configures OIDC.
The current alpha npm tarball bundles all tested desktop targets, without install scripts. See [release checklist](docs/RELEASE.md) for preflight, first-time owner authorization and limitations.
Android, per-platform packages, Grok, image editing, video/audio, job queue, Streamable HTTP and real-account verification remain pending.

## Security boundaries
Only trusted same-user local Agents should launch this process; stdio is not an OS sandbox.
The upstream Codex CLI maintains its own credential and configuration storage.
No user credentials belong on the build VPS or in CI. Provider output is not logged.

## License and auditability
Apache-2.0. Source, tests and CI are public. Published binaries are accompanied by SHA-256 checksums; release builds remain experimental until real-account verification. See [SECURITY.md](SECURITY.md). Never commit credentials, generated private media or local configuration.

MCP also exposes `asset_read` for images up to 4 MiB, using standard MCP image content. Larger images remain on disk. CI resolves one Cargo lock for all targets and publishes it, target-specific CycloneDX dependency SBOMs and signed GitHub build attestations. Verify extracted executables with `gh attestation verify ./omni -R Zhanfg/omni`. Cargo.lock and the Rust toolchain version are committed; byte-for-byte reproducibility across independent builds is not yet verified.

## Channel-first roadmap
See [channel architecture](docs/CHANNELS.md) and the [provider/channel catalog](providers/catalog.json). Catalog entries are discovery metadata, not active integrations. Only the experimental OpenAI Codex adapter is implemented today.
