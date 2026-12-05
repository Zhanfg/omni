# Local OAuth channel runtime

This experimental milestone adds four official account-login channels through the
MCP TypeScript client SDK: Recraft, Ideogram, Runway generation MCP, Higgsfield.
All OMNI orchestration, user interface and credential handling run on the local
machine. Only the provider's official HTTPS endpoints receive OAuth and tool
requests. No OMNI-hosted service is involved.

## Local setup (from source)

1. Obtain a trusted OMNI binary, or build with Cargo.
2. On the same device, install Node.js 20+ and install the locked optional OAuth
   bridge dependencies: `cd packages/oauth-bridge && npm ci --ignore-scripts`.
3. Set `OMNI_OAUTH_BRIDGE` to the absolute path of `packages/oauth-bridge/bridge.mjs`.
   Do not use an untrusted script or put provider credentials in this environment.
4. Generate a fresh random local access token (32+ characters) and set
   `OMNI_LOCAL_TOKEN` in your terminal without committing or sharing it.
5. Run `omni serve`. Open http://127.0.0.1:18360/ui and enter only that local token.
6. Select an OAuth channel, begin authorization, and follow the official
   authorization link in your browser. Return to the console and check status.
7. Discover the tools and their current input schemas. The operator must explicitly
   allow the specific generation tool names in `OMNI_OAUTH_ALLOWED_TOOLS` (JSON
   mapping from channel ID to array of exact tool names). Restarting currently
   clears OAuth sessions, so allowlist configuration takes effect after a restart
   and new login. Do not assume tool names, capabilities or cost.
8. Submit a tool call with explicit `allow_credits: true`. The provider decides
   actual consumption. Ideogram may have metered billing; Runway MCP uses Credits
   Mode, not Unlimited/Explore Mode. Never interpret this as free generation.

The allowlist defaults to empty. The bridge accepts only the four compiled official
endpoint URLs. HTTPS fetches are restricted to the respective provider domain and
subdomains; cross-origin redirects are refused. If a provider publishes a verified
third-party OAuth issuer, the operator may add its exact hostname to
`OMNI_OAUTH_TRUSTED_HOSTS`; do not add arbitrary domains. Provider compatibility
with loopback dynamic ports/DCR is unverified. No cookies, API keys or OAuth client
impersonation. Login can fail safely where a registered client is required.

## Local Agent integration

Use the authenticated local HTTP MCP endpoint to share the Web console session:
`http://127.0.0.1:18360/mcp`. Set an Authorization Bearer header containing the
local token through the client's own secret mechanism. This is a stateless
JSON-response Streamable HTTP subset (POST, no SSE or session ID). The existing
`omni mcp` stdio mode runs its own process; it does not share OAuth sessions or
jobs with the REST server. Codex CLI login remains handled by its official client.

MCP tools: provider_list, provider_status, provider_quota, image_generate,
asset_read, channel_tools, channel_call, job_submit, job_status, job_cancel.
Authentication is performed from the local Web console, not via agent tool calls.
The channel_call tool forwards standard MCP content from the selected approved
provider. Structured results and resource links may be provider-specific;
external assets are not automatically fetched. Unified per-provider image/video
parameter mappings and asset materialization are not implemented yet.

## REST

- GET /v1/providers: catalog including unimplemented candidates
- GET /v1/channels: optional OAuth bridge status
- POST /v1/channels/auth/begin, /status, /logout: {channel}
- POST /v1/channels/tools: {channel}
- POST /v1/channels/call: {channel,tool,arguments,allow_credits}
- POST /v1/jobs: {kind:"image" or "channel_tool",request:{...}}
- GET /v1/jobs and GET /v1/jobs/{id}; DELETE /v1/jobs/{id} cancels queued work only.
- POST /mcp: local authenticated MCP

Jobs are process-local, serial, with bounded retention (16 entries); they are not
durable. No retry or paid fallback on ambiguous submission. Running upstream
charges cannot be undone; running cancellation is not implemented. OAuth
credentials are memory-only inside a child process, isolated per channel.
Logout forgets local state, not necessarily the upstream grant; use the vendor's
account settings to revoke authorization. Multi-account persistent encrypted
storage, provider-specific quotas/quotes and live generation tests remain pending.
The optional bridge is currently installed from source, not bundled in the npm
native CLI tarball.
