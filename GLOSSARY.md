# Standalone Embeddable CMS

A modular blog and content management web service embedded alongside any host website, reusing the host's identity system and database without owning host authentication.

## Host Integration

**Host Application**:
The external website or platform that embeds this CMS, authenticates users, issues identity tokens, and provides the shared database.
_Avoid_: Parent app, consumer, client website

**Base URL**:
The host-configured root address and optional path prefix under which the CMS exposes its front and admin surfaces.
_Avoid_: API prefix, root path, host prefix

**Front Surface**:
The public and reader-facing route surface mounted under `blog/front/...` for reading posts, viewing author profiles, liking, and commenting.
_Avoid_: Public API, user pages, viewer side

**Admin Surface**:
The privileged editorial and management route surface mounted under `blog/admin/...` for post CRUD, author management, and comment moderation.
_Avoid_: Back-office, dashboard, panel

## Identity & Access

**Actor**:
A verified person interacting with the CMS, identified by the host application's external user identifier, roles, and permissions.
_Avoid_: Account, user, principal

**Administrator**:
An actor with full privileges across the admin surface, recognized through host-assigned admin roles or an explicit admin flag.
_Avoid_: Superuser, operator, staff

**Debug Auth Bypass**:
A local-development mode that skips cookie and JWT verification and injects a synthetic actor for rapid testing.
_Avoid_: Dev mode, no-auth mode, mock login

## Content & Engagement

**Author**:
A content creator whose public display profile (name, bio, avatar, website) is shown alongside posts and comments.
_Avoid_: Writer, blogger, publisher

**Post**:
A blog entry authored for publication, moving through draft, published, and archived states.
_Avoid_: Article, blog, entry

**Comment**:
A text response written by an authenticated actor on a post, editable by its owner or moderated by an administrator.
_Avoid_: Reply, feedback, note

**Like**:
An idempotent endorsement placed by an authenticated actor on a post.
_Avoid_: Upvote, favorite, reaction
