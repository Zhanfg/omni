# Release checklist

## Automated preflight

- Locked Rust dependencies and toolchain; five desktop platform tests.
- Linux mocked provider integration, including MCP image data and asset retrieval.
- Package installation with npm and Bun, no install scripts.
- Per-target CycloneDX SBOMs, SHA-256 sums and GitHub build attestations.
- Verify provenance for the exact package, then run npm publish --dry-run only.
- Publish workflow is manually dispatched. By default it performs preflight only. Never turn on publish until the owner has approved publication and the scope is registered.

## Local real-account test (not automated)

Use a trusted local device, never CI or the build VPS. Install the official Codex CLI, sign in with ChatGPT, and verify account type with OMNI. For REST use a random local bearer token (at least 32 characters); send a small image prompt, check the returned local file and MCP asset_read, and confirm usage and billing in the official account. Do not paste credentials or private media into issues. A successful mocked test is not evidence of working subscription image generation. Codex rate limits are not a separate image quota.

## First npm publication

The proposed package is @omni-runtime/cli; scope ownership is not established. The owner must create or control the npm scope and complete npm authentication and any required initial package setup. For trusted publishing, use the GitHub repository Zhanfg/omni and workflow filename publish.yml. Check the registry's current trusted publisher requirements and package ownership. The manual workflow verifies the exact built tarball before publication. Do not provide npm credentials to OMNI, providers, or CI.

## Remaining scope

Grok official CLI login, device login and cached-authentication probe are implemented experimentally; subscription-only billing and automated media generation are not verified and remain disabled. OpenAI image generation remains an experimental bridge; the Sign in with ChatGPT preview does not expose image generation. No verified provider-specific video/audio/3D adapters, Android binary or cross-platform byte-identical reproducibility are claimed yet. Local stateless HTTP MCP, bundled OAuth bridge and generic mapped media requests are experimental.

Upstream references:
- https://github.com/openai/codex
- https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations
- https://github.com/xai-org/grok-build
