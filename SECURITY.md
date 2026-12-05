# Security policy

OMNI is a local-first experimental runtime. Report security issues using GitHub private vulnerability reporting when enabled. Do not post credentials, account identifiers, private media, or exploit details in public issues.

## Trust boundaries

- REST binds to loopback and requires a local bearer token. MCP stdio is intended for trusted local clients.
- Provider credentials are managed by official local clients; no credentials or generated private media belong in the repository or CI.
- No third-party relay, telemetry, or automatic paid API fallback.
- Review provider permissions before use. Real subscription authorization and image generation have not yet been verified end-to-end.
- SHA-256 release checksums detect corruption; they do not alone establish trusted origin or reproducible builds.

Only the latest development version is currently maintained. This alpha has not undergone an independent security audit.
