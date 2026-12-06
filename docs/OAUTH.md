# Local OAuth channel runtime

This experimental milestone adds four official account-login channels through the
MCP TypeScript client SDK: Recraft, Ideogram, Runway generation MCP, Higgsfield.
All OMNI orchestration, user interface and credential handling run on the local
machine. Only the provider's official HTTPS endpoints receive OAuth and tool
requests. No OMNI-hosted service is involved.

## Local setup

1. Install a verified OMNI npm tarball with Node.js 20+ (npm or Bun). It contains
   the OAuth bridge and its locked bundled dependencies. No install script or
   additional dependency download is necessary.
2. For a standalone native executable built from source, optionally install the
   bridge with `cd packages/oauth-bridge && npm ci --ignore-scripts`.
3. Only for standalone native/source use, set `OMNI_OAUTH_BRIDGE` to the absolute
   bridge script path. Do not use an untrusted script or put provider credentials
   in the environment. The packaged CLI locates its bundled script automatically.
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
asset_read, channel_tools, channel_call, media_generate, job_submit, job_status, job_cancel.
Authentication is performed from the local Web console, not via agent tool calls.
The channel_call tool forwards provider text and resource links and materializes
supported inline media to local assets. Provider-specific structured results
are untrusted metadata; external links are not automatically fetched. Image and
audio assets up to 4 MiB can be returned as standard MCP content via asset_read;
other assets use local paths or authenticated REST. Header signatures are checked,
but the media is not fully decoded or sanitized. The bridge response limit
remains 8 MiB.

## Unified media request

POST /v1/media/generations or MCP media_generate accepts type (image, video,
audio, music), prompt, channel, billing_mode and optional generation parameters.
Only the Codex image path is built in. Other channels require an operator-authored
mapping in OMNI_MEDIA_MAP, with exact tool and argument names obtained from
live tool discovery. Example shape (illustrative, not a real provider tool):
```json
{"recraft.mcp":{"image":{"tool":"YOUR_DISCOVERED_TOOL","fields":{"prompt":"YOUR_PROMPT_FIELD","aspect_ratio":"YOUR_RATIO_FIELD"}}}}
```
Mappings can include fixed arguments. The tool must also be in the separate
OMNI_OAUTH_ALLOWED_TOOLS allowlist. At runtime the tool is rediscovered and
argument names/required fields are checked against its schema. Unknown mapped
parameters fail rather than being ignored. Calls require billing_mode
account_credits and allow_credits true. Auto currently selects Codex only for
subscription image requests; there is no implicit metered or paid fallback.
A mapping is not proof of actual account entitlement or tool correctness.

## REST

- GET /v1/providers: catalog including unimplemented candidates
- GET /v1/channels: optional OAuth bridge status
- POST /v1/channels/auth/begin, /status, /logout: {channel}
- POST /v1/channels/tools: {channel}
- POST /v1/channels/call: {channel,tool,arguments,allow_credits}
- POST /v1/jobs: {kind:"image", "media" or "channel_tool",request:{...}}
- GET /v1/jobs and GET /v1/jobs/{id}; DELETE /v1/jobs/{id} cancels queued work only.
- POST /mcp: local authenticated MCP

REST jobs are serial, with at most 16 active entries and 64 retained records. Sanitized metadata and local asset IDs are atomically stored under OMNI_HOME/job-history. Running jobs become unknown_submission after restart; queued jobs become canceled. No prompt or provider response body is persisted. Stdio jobs remain process-local. No retry or paid fallback on ambiguous submission. Running upstream
charges cannot be undone; running cancellation is not implemented. OAuth
credentials are memory-only inside a child process, isolated per channel.
Logout forgets local state, not necessarily the upstream grant; use the vendor's
account settings to revoke authorization. Named OAuth account sessions are isolated. Optional encrypted file storage is available; OS keychain storage, provider-specific quotas/quotes and live generation tests remain pending.
The bridge is bundled in the alpha.4 npm CLI tarball; raw native binaries can still run without Node. OAuth sessions remain in memory only.

## Manual web handoff
The local console also supports explicit file selection and authenticated POST /v1/assets/import (raw supported media bytes, matching Content-Type, max 36 MiB). This is a user-driven import, not programmatic generation via a consumer web account. Preview uses local blob URLs; no automatic upstream downloads.


## Named accounts (alpha.5)

Use an explicit account alias (1–32 ASCII letters, digits, hyphen or underscore,
starting with a letter or digit) when beginning authorization and in status,
logout, tools, channel_call or media_generate requests. Omission selects
"default". Up to eight sessions per OAuth channel can coexist. The WebUI exposes
an alias input. The alias is local metadata, not a verified provider identity;
select the correct account at the official authorization page. No automatic
account rotation or quota pooling. Credentials remain in memory by default. Optional encrypted persistence is described below.

## Official Grok CLI authorization

Install the official Grok Build CLI separately on the local device.
- `omni login grok` — official browser login.
- `omni login grok --device-auth` — official device-code login.
- `omni cli-status grok` — experimental cached-token ACP authentication probe.
- `omni logout grok` — delegates logout to the official CLI.
- `omni cli grok` — opens the official interactive CLI. Its own /imagine command
  can be used if the account supports it; manually import the output into OMNI.

The status probe does not submit a generation request or read auth.json. It
removes common API-key environment variables and explicitly selects cached_token,
without exposing any token. Acceptance is not proof of media entitlement or
subscription-only billing. Automatic Grok image/video generation remains disabled.

References: https://docs.grok.com/build/cli/reference and
https://docs.grok.com/build/cli/headless-scripting.


## Optional encrypted OAuth vault (alpha.6)

Default: memory-only sessions, no disk credential records. To opt in, supply
OMNI_VAULT_PASSPHRASE to your local OMNI process using your own trusted secret
injection mechanism. Use a strong unique passphrase of at least 16 characters;
never put it in a command line, Git, shared terminal history, CI, or the local
web page. Do not set this on the build VPS. This is not an OS keyring.

The vault uses scrypt (N=32768, r=8, p=1) and AES-256-GCM, fresh random salt
and nonce per write, with authenticated channel/account binding. It stores
OAuth client registration, issuer, callback metadata and tokens as ciphertext
under OMNI_HOME/oauth-vault. Unix directory/file permissions are 0700/0600;
on Windows use a user-private OMNI_HOME with appropriate ACLs. Protect the
device and process environment: same-user malware, debuggers or administrators
may still access live secrets. No plaintext credential file, token export,
or remote storage. Losing the passphrase means reauthorization is required.

Successful authorization saves the encrypted session, and token updates refresh
the record. After restart, select the same channel and account alias and click
Restore saved OAuth session, or POST /v1/channels/auth/restore with the channel
and account. Restore attempts only the existing official authorization;
it does not silently open a browser or change accounts. If the grant is expired,
revoked or incompatible, explicitly log in again. Provider live refresh and
dynamic-client compatibility still require testing. Logout with the vault
enabled and correct passphrase deletes that local record; with the vault
disabled, existing ciphertext is unchanged. Upstream grant revocation remains
a separate provider action.
