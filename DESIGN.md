<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
SPDX-License-Identifier: Apache-2.0
-->

# Lend8:Amendments - Detailed Design Document

## 1. Scope & Context

The service owns the `amendments` schema of the `lend8` database and the
`lend8:amendments` service identity. It owns no platform infrastructure and no
other service's tables.

```mermaid
graph TD
    Caller -->|"user token via BFF"| Svc[Lend8:Amendments]
    Svc -->|"FORCE RLS / amendments schema"| PG[(lend8 database)]
    Svc -->|"outbox / POST /v1/produce"| Bus[Sentin8:Bus]
    Svc -->|"POST /v1/audit"| Sys[Sentin8:Sys]
    Svc -->|"verify token"| Auth[Sentin8:Auth]
    Svc -->|"step-5 policy"| Shield[Shield]
```

## 2. Runtime Architecture

- Listen port from `LEND8_AMENDMENTS_PORT`; DSN from
  `LEND8_AMENDMENTS_DATABASE_URL`.
- Boots on the platform `sentin8::shell`.
- Every mutating handler opens a transaction, sets the tenant context, writes
  the domain row, writes the outbox row and writes the audit event, then
  commits.

## 3. Data Model

`amendments.amendments` is keyed by `(env_id, id)` and indexed on
`(env_id, mortgage_id, created_at DESC)`.

Every table enables and forces row-level security on `env_id`; the handler
sets `sentin8_set_tenant_context($1)` on the transaction before the first
query.

## 4. API Surface

| Route | Purpose | Scope |
|---|---|---|
| `POST /v1/amendments` | Record an amendment against a deal | `lend8:amendments:amendments:write` |
| `GET /v1/amendments` | List amendments (deal filter) | `lend8:amendments:amendments:read` |
| `GET /v1/amendments/{id}` | Read one amendment | `lend8:amendments:amendments:read` |

### Operator surface (SDUI)

| Page | Purpose |
|---|---|
| `overview` |
| `amendments` |
| `amendments/new` |
| `settings` |

Each page is served at `GET /v1/admin/ui/{page}`; its data endpoint is served
at `/v1/admin{endpoint}` and its form submit at `/v1/admin/{resource}`.

### Emitted events

| Event | Fires when |
|---|---|
| `lend8:amendments:amendment:posted` | An amendment is recorded against a deal |

## 5. Cross-Cutting Concerns

### Authentication

Every handler verifies the bearer token (or resolves a certificate workload
identity for M2M) then evaluates the Shield policy action for the resource. A
missing scope is `403`; a missing or invalid token is `401`.

### Tenant isolation

Every table enables and forces row-level security on `env_id`; the handler
sets the tenant context and binds `env_id` explicitly in every statement.

### Audit

Every mutating handler writes an audit event in the same transaction. The
shell pushes pending journal rows to `Sentin8:Sys` and retries on failure.

### Health and readiness

`/v1/health` returns status, service name, version and build hash.

## 6. Failure Modes & Recovery

| Situation | Behavior |
|---|---|
| Bus outage | Outbox rows persist and relay retries; no event is lost |
| Sys audit outage | Journal rows persist and the push loop retries |
| Database outage | Handler returns 500; no partial write survives the transaction |

## 7. Concurrency & Performance Model

- Reads are bounded (`LIMIT 200`) and indexed on the entity key.
- Mutating writes lock the target row (`FOR UPDATE`) where a transition is
  checked before it is applied.

## 8. Invariants, Insecure-Defaults Rejected, Unsafe Rationale

- An amendment always applies to an existing mortgage; it never creates a deal.
- The amendment status is one of the deal lifecycle statuses (`draft`, `posted`, `active`, `completed`, `declined`, `expired`, `cancelled`).
- Documents are object keys only; document content lives in Sentin8:Storage.
- The amendment row, the outbox row and the audit event are written in one transaction.

## 9. Testing Strategy

- Unit tests pin the validation and rule set.
- Contract tests pin the SDUI surface and the OpenAPI document.
- The end-to-end suite drives the browser through the BFF proxy only.

## 10. Open Questions

- The provider integration for the related external account stays an operator
  choice resolved by credential reference.
