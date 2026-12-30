---
status: accepted
---

# Delegate Identity and Authentication to Host JWTs

This CMS is embedded into existing websites that already manage accounts, logins, and sessions. Rather than duplicating user tables or login flows, the CMS accepts signed JWTs issued by the host application via either the `Authorization: Bearer` header or a host-configured HTTP cookie, mapping arbitrary host claim names (`sub`, `role`/`roles`, `is_admin`, `permissions`) into a canonical `Actor`.

## Consequences

- The CMS exposes no registration, password, or login endpoints.
- Host user identifiers are stored as opaque strings (`ExternalUserId`), never assumed to be UUIDs.
- Local development without a running host identity provider is supported via an explicit, opt-in Debug Auth Bypass mode that defaults to disabled.
