-- SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
-- SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
-- SPDX-FileCopyrightText: Copyright Contributors to the Lend8:Amendments
-- SPDX-License-Identifier: Apache-2.0

-- Lend8:Amendments - schema `amendments`: deal amendment records. An
-- amendment applies to an existing mortgage; it never creates a deal.

CREATE SCHEMA IF NOT EXISTS amendments;

CREATE TABLE IF NOT EXISTS amendments.amendments (
    id              UUID NOT NULL,
    env_id          UUID NOT NULL,
    mortgage_id     UUID NOT NULL,
    status          TEXT NOT NULL,
    notes           TEXT NOT NULL DEFAULT '',
    documents       TEXT[] NOT NULL DEFAULT '{}',
    applies_on      TIMESTAMPTZ NOT NULL DEFAULT now(),
    recorded_by     UUID NOT NULL,
    private_hidden  BOOLEAN NOT NULL DEFAULT false,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, id)
);
CREATE INDEX IF NOT EXISTS idx_amendments_mortgage
    ON amendments.amendments (env_id, mortgage_id, created_at DESC);

ALTER TABLE amendments.amendments ENABLE ROW LEVEL SECURITY;
ALTER TABLE amendments.amendments FORCE ROW LEVEL SECURITY;
CREATE POLICY amendments_amendments_tenant ON amendments.amendments
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

-- Local outbox (DBX producer path: written in the same transaction as the
-- domain change; the shell's relay drains it to Sentin8:Bus).
CREATE TABLE IF NOT EXISTS amendments.outbox (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id              UUID NOT NULL,
    event_type          TEXT NOT NULL,
    stream_family       TEXT NOT NULL,
    payload             JSONB NOT NULL,
    publisher_id_token  TEXT,
    publisher_subject   TEXT,
    relayed             BOOLEAN NOT NULL DEFAULT false,
    relayed_at          TIMESTAMPTZ,
    relay_attempts      INTEGER NOT NULL DEFAULT 0,
    next_retry_at       TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_amendments_outbox_unrelayed
    ON amendments.outbox (created_at) WHERE relayed = false;
ALTER TABLE amendments.outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE amendments.outbox FORCE ROW LEVEL SECURITY;
CREATE POLICY amendments_outbox_select ON amendments.outbox FOR SELECT
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
CREATE POLICY amendments_outbox_insert ON amendments.outbox FOR INSERT
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
CREATE POLICY amendments_outbox_update ON amendments.outbox FOR UPDATE
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

CREATE OR REPLACE FUNCTION amendments.amendments_notify_outbox() RETURNS TRIGGER
LANGUAGE plpgsql AS $fn$
BEGIN
    PERFORM pg_notify('amendments_outbox_changed', '');
    RETURN NEW;
END;
$fn$;
DROP TRIGGER IF EXISTS amendments_outbox_notify ON amendments.outbox;
CREATE TRIGGER amendments_outbox_notify AFTER INSERT ON amendments.outbox
    FOR EACH ROW EXECUTE FUNCTION amendments.amendments_notify_outbox();

-- Local audit spill journal (pushed to Sentin8:Sys by the shell).
CREATE TABLE IF NOT EXISTS amendments.audit_journal (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    action          TEXT NOT NULL,
    target_resource_type TEXT,
    target_resource_id    TEXT,
    actor_user_id   TEXT,
    actor_subject_type TEXT,
    severity        TEXT NOT NULL DEFAULT 'info',
    correlation_id  TEXT,
    before_state    JSONB,
    after_state     JSONB,
    details         JSONB,
    pushed          BOOLEAN NOT NULL DEFAULT false,
    pushed_at       TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_amendments_audit_journal_unpushed
    ON amendments.audit_journal (created_at) WHERE pushed = false;
ALTER TABLE amendments.audit_journal ENABLE ROW LEVEL SECURITY;
ALTER TABLE amendments.audit_journal FORCE ROW LEVEL SECURITY;
CREATE POLICY amendments_audit_journal_dml ON amendments.audit_journal
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'lend8_amendments_service') THEN
        ALTER ROLE lend8_amendments_service SET search_path = amendments, public;
        GRANT USAGE ON SCHEMA amendments TO lend8_amendments_service;
        GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA amendments TO lend8_amendments_service;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA amendments TO lend8_amendments_service;
    END IF;
END $$;
