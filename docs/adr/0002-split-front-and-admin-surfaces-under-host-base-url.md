---
status: accepted
---

# Split Front and Admin Surfaces Under a Host-Configured Base URL

Host websites mount the CMS behind diverse reverse proxies and path prefixes while needing strict separation between public/reader traffic and editorial administration. Every CMS module exposes separate `front` and `admin` routers mounted under `{base_url}/blog/front/...` and `{base_url}/blog/admin/...`, where `CMS_BASE_URL` sets the host origin and optional mount prefix.

## Consequences

- Host reverse proxies, WAF rules, and rate limiters can apply distinct policies to `blog/front` and `blog/admin` by path prefix alone.
- A surface-level authorization guard protects the entire `blog/admin` subtree against unauthenticated or non-privileged access in addition to per-action domain checks.
