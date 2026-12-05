# Channel-first media architecture (proposal)

The registry is a catalog, not a claim of working integration. A platform may have many products, each with several auth and execution methods. A model name never identifies an entitlement. Track platform, product/channel, account identity, token audience, scopes, billing pool and capability independently. No consumer website login implies API authorization.

## Local architecture
REST and stdio MCP -> typed generation request -> capability/entitlement policy -> channel router -> provider adapter -> validated local asset. The local WebUI is a control panel, not a cloned login page. Browser sign-in uses the system browser and registered public clients (PKCE / loopback callback / device authorization when supported). Each callback has a one-time state, an expected issuer and a short deadline; use a provider-registered port if required. Only official provider endpoints are contacted; no third-party relay or hosted OMNI. Official upstream MCP is an optional direct connection to the vendor itself, not an OMNI deployment; disable network providers for fully offline mode.

## Adapter contracts (proposed)
discover, authorize, status, capabilities, quote, submit, poll, cancel, fetch, revoke. Separate authentication, transport and billing modules; credentials never become MCP tool output. Support official OAuth MCP, official CLI/ACP/JSON-RPC, public REST/SDK, local inference HTTP and a user-driven browser handoff. Browser handoff means open the official site and allow the user to generate/download/import; it is not automated scraping. Do not use private endpoints, borrow OAuth client IDs, export cookies, bypass account restrictions or silently switch to separately billed API.

## Routing
Require explicit opt-in for separate API charges and unknown or metered billing; prefer verified account entitlements. Model capability includes generate/edit, reference images, aspect ratio, quality, output count, maximum asset size, formats. Unsupported inputs are explicit errors, not silently ignored. A confirmed quota exhaustion never triggers automatic paid fallback. An ambiguous submission is reconciled before retry; never duplicate a potentially charged job. Local task states: awaiting_authorization, awaiting_user, queued, submitted, running, completed, failed, canceled, unknown_submission. Persist task IDs, hashes and usage receipts, not upstream credentials. Allow separate accounts only with explicit selection, not to evade limits.

## First integrations
Official Recraft, Ideogram, Runway generation MCP and Higgsfield MCP/CLI are candidates for account-backed generation. HF inference-api OAuth scope is another candidate, but overage billing must be explicitly controlled. Codex built-in image generation is separate from Sign in with ChatGPT preview (image tool currently unsupported there). Google Flow and Gemini consumer web are separate from Cloud/API billing. See providers/catalog.json for channel evidence and current status. Midjourney prohibits unauthorized automation; manual user handoff only.

All new adapters require contract tests and a local real-account verification of generation, billing and entitlement before enabling by default. Current binary only implements the experimental Codex bridge. Other channels are inventory entries, not functional integrations.
