<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
SPDX-License-Identifier: Apache-2.0
-->

# Lend8:Amendments - deal amendment records.

Deal amendment records.

## Use cases

- An amendment always applies to an existing mortgage; it never creates a deal.
- The amendment status is one of the deal lifecycle statuses (`draft`, `posted`, `active`, `completed`, `declined`, `expired`, `cancelled`).
- Documents are object keys only; document content lives in Sentin8:Storage.
- The amendment row, the outbox row and the audit event are written in one transaction.

## Full documentation

See [README.md](README.md), [DESIGN.md](DESIGN.md) and [BUSINESS.md](BUSINESS.md).
