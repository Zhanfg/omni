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
Stdio and a local stateless JSON-response HTTP MCP endpoint are available. MCP returns local paths and metadata. Not a remote connector.

## Distribution
Proposed package @omni-runtime/cli (scope ownership unverified).
GitHub Actions compiles, tests and packages native binaries in a public prerelease. No Actions artifact storage is required. The manual publishing workflow verifies the source revision and successful build before npm publishing.
No npm publishing until the owner authorizes the package and configures OIDC.
The current alpha npm tarball bundles all tested desktop targets, without install scripts. See [release checklist](docs/RELEASE.md) for preflight, first-time owner authorization and limitations.
Android, per-platform packages, Grok, provider-specific image editing and video/audio mappings, full upstream task reconciliation and real-account verification remain pending.

## Security boundaries
Only trusted same-user local Agents should launch this process; stdio is not an OS sandbox.
The upstream Codex CLI maintains its own credential and configuration storage.
No user credentials belong on the build VPS or in CI. Provider output is not logged.

## License and auditability
Apache-2.0. Source, tests and CI are public. Published binaries are accompanied by SHA-256 checksums; release builds remain experimental until real-account verification. See [SECURITY.md](SECURITY.md). Never commit credentials, generated private media or local configuration.

MCP also exposes `asset_read` for images up to 4 MiB, using standard MCP image content. Larger images remain on disk. CI resolves one Cargo lock for all targets and publishes it, target-specific CycloneDX dependency SBOMs and signed GitHub build attestations. Verify extracted executables with `gh attestation verify ./omni -R Zhanfg/omni`. Cargo.lock and the Rust toolchain version are committed; byte-for-byte reproducibility across independent builds is not yet verified.

## Channel-first roadmap
See [channel architecture](docs/CHANNELS.md) and the [provider/channel catalog](providers/catalog.json). Catalog entries are discovery metadata, not active integrations. The experimental Codex adapter and four official account-login MCP bridge endpoints are implemented; live account testing is pending.

## OAuth channel runtime (alpha.6)
See [local setup, authorization, Web console and Agent integration](docs/OAUTH.md). Bundled Node 20+ bridge in npm package, memory-only OAuth credentials by default, direct provider HTTPS, tool discovery and explicit local tool allowlist. No npm release yet.

The experimental unified media endpoint supports operator-configured tool mappings and local inline image/audio/video asset materialization. It does not imply that every catalog platform has an active integration.

Alpha.5 adds isolated named OAuth account sessions, official Grok CLI login/status handoff and sanitized restart-safe REST job history. See docs/OAUTH.md for limitations.

Alpha.6 introduces optional passphrase-encrypted OAuth session persistence and explicit restore. It is not an OS keychain integration.
