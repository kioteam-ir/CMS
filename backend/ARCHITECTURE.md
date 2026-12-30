# CMS Backend — Modular Architecture

This backend is structured as a **Rust Cargo Workspace Modular Monolith** built with **Axum + Tokio + Tower**. It is designed to run as a standalone container added to any host application's Docker setup, connecting directly to the **host application's existing database** and validating the **host application's existing JWT tokens**.

## Workspace Layout

```text
cms/
├── frontend/                   # Reserved for future frontend UI
└── backend/
    ├── Cargo.toml              # Cargo workspace manifest & shared dependencies
    ├── .env.example            # 12-factor host integration configuration
    ├── ARCHITECTURE.md         # This document
    ├── apps/
    │   └── server/             # Composition root (`cms-server`): config, wiring, HTTP server, health probes
    └── crates/
        ├── cms-core/           # Shared kernel: IDs, Actor/Permission, AuthorLookup seam, Pagination, CoreError
        ├── cms-db/             # Host DB integration: StorageNamespace (schema/prefix), isolated migrations, DatabaseHandle
        ├── cms-auth/           # Host JWT (Bearer + Cookie), Debug Auth Bypass, RBAC policy, surface middleware & `/auth/me`
        ├── cms-authors/        # Author profiles & public metadata (`front_router` + `admin_router`)
        ├── cms-blog/           # Blog posts: public reading (`front_router`) + admin CRUD & editing (`admin_router`)
        └── cms-engagement/     # User likes & comments (`front_router`) + comment moderation (`admin_router`)
```

## Crate Dependency Graph (Strictly Acyclic)

```text
                   ┌──────────────┐
                   │  cms-server  │  (Composition root — the only crate wiring everything)
                   └──────┬───────┘
      ┌──────────┬────────┼────────┬───────────┐
      ▼          ▼        ▼        ▼           ▼
  ┌────────┐ ┌────────┐ ┌───────┐ ┌─────────┐ ┌────────────────┐
  │ cms-db │ │cms-auth│ │cms-   │ │cms-     │ │cms-engagement  │
  │        │ │        │ │blog   │ │authors  │ │                │
  └───┬────┘ └───┬────┘ └───┬───┘ └────┬────┘ └───────┬────────┘
      │          │      ┌───┘          │              │
      │          │      ▼              ▼              ▼
      │          └──────┴──────────────┴──────────────┘
      │                                │
      ▼                                ▼
  ┌───────────────────────────────────────────────────┐
  │                     cms-core                      │
  └───────────────────────────────────────────────────┘
```

- Feature crates (`cms-authors`, `cms-blog`, `cms-engagement`) **never depend on each other** and **never depend on concrete database drivers**.
- Cross-module reads flow through minimal trait seams (`AuthorLookup` in `cms-core`, `PostExistenceChecker` in `cms-engagement`) wired only in `apps/server`.
- Each feature crate follows the same internal layout: `domain.rs` (entities & invariants), `ports.rs` (repository traits), `service.rs` (use cases & authorization checks), `http.rs` (Axum router & handlers), and `memory.rs` (in-memory adapter for local dev/testing).

## Host Integration Contracts

### 1. Shared Host Database Isolation (`cms-db`)
- **No separate database required**: attaches to the host's `DATABASE_URL`.
- **Zero table collisions**: `StorageNamespace` enforces validated optional schema (`CMS_DB_SCHEMA`, e.g., `cms`) and table prefix (`CMS_DB_TABLE_PREFIX`, default `cms_`).
- **Isolated migration ledger**: tracks CMS migrations in `CMS_DB_MIGRATIONS_TABLE` (default `_cms_schema_migrations`) so host migration tools (Prisma, Alembic, Django, SQLx, etc.) are never affected.
- **Conservative pool defaults**: defaults to `max_connections = 5` so CMS never starves the host app's DB connection budget.

### 2. Host JWT Authentication & Authorization (`cms-auth`)
- **No duplicate user/login tables**: verifies tokens issued by the host app (`HS256/384/512`, `RS256`, `ES256`) from `Authorization: Bearer <token>` or configurable cookies (`CMS_JWT_COOKIE_NAME`).
- **Flexible claim mapping**: adapts to any host JWT schema (`sub` / numeric user IDs, `role` or `roles`, `is_admin`, `permissions`, `name`, `email`, and configurable admin role names).
- **Defense-in-depth surfaces**: `require_admin_surface_middleware` guards the entire `blog/admin` subtree while services enforce fine-grained `Permission` checks (`AuthenticatedUser`, `OptionalUser`, `RequireAdmin`, `RequireAdminSurface`).
- **Local-dev bypass**: opt-in `CMS_DEBUG_SKIP_AUTH=true` skips cookie & JWT validation and injects a synthetic debug actor (with optional `X-Debug-*` header overrides for testing roles/anonymous flows).

### 3. Host Base URL, Route Surfaces & Swagger UI (`cms-server`)
- **`CMS_BASE_URL`**: accepts a full host URL (`https://example.com`, `https://example.com/api`) or path prefix (`/api`, `""`).
- **Front Surface (`{base_url}/blog/front/...`)**: public post reading, author display profiles, self-profile editing, likes, comments, and `/auth/me`.
- **Admin Surface (`{base_url}/blog/admin/...`)**: admin/editor post CRUD, author management, comment moderation, and `/auth/me`.
- **Interactive API Docs (`{base_url}/blog/docs`)**: vendored Swagger UI and OpenAPI 3 JSON (`{base_url}/blog/docs/openapi.json`) composed modularly from each crate's `OpenApi` spec, toggleable via `CMS_DOCS_ENABLED`.
