---
status: accepted
---

# Share the Host Application Database via an Isolated Storage Namespace

Users deploy this CMS by adding its container to their existing Docker stack and pointing it at their existing database rather than provisioning a dedicated database server. To avoid schema or migration collisions with the host application, all CMS tables use a validated optional schema and configurable table prefix (`cms_`), tracked in an isolated migration ledger (`_cms_schema_migrations`), with conservative connection pool defaults.

## Consequences

- Host migration tools (Prisma, Alembic, Django, SQLx, etc.) are never disrupted by CMS schema changes.
- Concrete SQL repository adapters must qualify every table and migration ledger name through `StorageNamespace`.
