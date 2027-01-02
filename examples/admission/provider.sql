-- Install only in a fresh test cluster. The function owner cannot log in.
CREATE ROLE gate_owner NOLOGIN;
CREATE ROLE gate_client NOLOGIN;
CREATE SCHEMA gate AUTHORIZATION gate_owner;
SET ROLE gate_owner;
SET search_path = gate, pg_catalog;

CREATE TYPE history AS ENUM ('Fresh', 'Retry', 'Changed');
CREATE TYPE decision AS ENUM ('Admit', 'Replay', 'InvalidInput', 'AlreadyCompleted', 'Conflict',
                              'NotAuthorized', 'NotFound');
CREATE TABLE policy (
    used boolean NOT NULL,
    request history NOT NULL,
    action decision NOT NULL,
    PRIMARY KEY (used, request)
);

CREATE TABLE scanner (
    uid uuid PRIMARY KEY,
    tenant_uid uuid NOT NULL,
    login name NOT NULL UNIQUE,
    enabled boolean NOT NULL DEFAULT true,
    UNIQUE (tenant_uid, uid)
);
CREATE TABLE ticket (
    uid uuid PRIMARY KEY,
    tenant_uid uuid NOT NULL,
    ticket_id text NOT NULL,
    UNIQUE (tenant_uid, uid),
    UNIQUE (tenant_uid, ticket_id)
);

-- Existence of this immutable receipt is the authoritative admission state.
CREATE TABLE admission (
    ticket_uid uuid PRIMARY KEY,
    tenant_uid uuid NOT NULL,
    scanner_uid uuid NOT NULL,
    request_id uuid,
    admit_time timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY (tenant_uid, ticket_uid) REFERENCES ticket (tenant_uid, uid),
    FOREIGN KEY (tenant_uid, scanner_uid) REFERENCES scanner (tenant_uid, uid),
    UNIQUE (tenant_uid, request_id)
);
CREATE INDEX admission_scanner_idx ON admission (tenant_uid, scanner_uid);

-- These relations describe one specific action. The receipt carries its
-- actor, resource, time and request identity without duplicating personal data.
CREATE TABLE admission_audit (
    ticket_uid uuid PRIMARY KEY REFERENCES admission,
    create_time timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE admission_outbox (
    uid uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    ticket_uid uuid NOT NULL UNIQUE REFERENCES admission,
    create_time timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE entrance_projection (
    event_uid uuid PRIMARY KEY REFERENCES admission_outbox,
    ticket_uid uuid NOT NULL UNIQUE REFERENCES admission
);

CREATE FUNCTION admit_ticket(resource_name text, request_id_text text DEFAULT NULL,
                             validate_only boolean DEFAULT false)
RETURNS TABLE (outcome decision, admit_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, gate, pg_temp AS $$
DECLARE
    actor scanner%ROWTYPE;
    target uuid;
    key uuid;
    previous admission%ROWTYPE;
    prior history;
    action decision;
    already_used boolean;
BEGIN
    SELECT * INTO actor FROM scanner WHERE login = session_user AND enabled FOR SHARE;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'NotAuthorized'::decision, NULL::timestamptz;
        RETURN;
    END IF;
    IF resource_name IS NULL OR resource_name COLLATE "C" !~ '^tickets/[a-z]([a-z0-9-]{0,61}[a-z0-9])?$'
       OR validate_only IS NULL OR (request_id_text IS NOT NULL AND request_id_text COLLATE "C"
       !~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-4[0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$') THEN
        RETURN QUERY SELECT 'InvalidInput'::decision, NULL::timestamptz;
        RETURN;
    END IF;
    key := request_id_text::uuid;
    IF current_setting('transaction_isolation') <> 'read committed' THEN
        RAISE EXCEPTION 'Admission requires read committed isolation';
    END IF;

    -- Serialize only this ticket. Read the receipt in a new statement after
    -- acquiring the lock so a waiter sees the preceding transaction's commit.
    SELECT uid INTO target FROM ticket
    WHERE tenant_uid = actor.tenant_uid AND ticket_id = split_part(resource_name, '/', 2)
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'NotFound'::decision, NULL::timestamptz;
        RETURN;
    END IF;

    SELECT EXISTS (SELECT FROM admission WHERE ticket_uid = target) INTO already_used;
    FOR pass IN 1..2 LOOP
        SELECT * INTO previous FROM admission
        WHERE tenant_uid = actor.tenant_uid AND request_id = key;
        prior := CASE
            WHEN NOT FOUND THEN 'Fresh'::history
            WHEN previous.ticket_uid = target AND previous.scanner_uid = actor.uid THEN 'Retry'::history
            ELSE 'Changed'::history
        END;
        SELECT p.action INTO STRICT action FROM policy p
        WHERE p.used = already_used AND p.request = prior;

        IF action = 'Replay' THEN
            IF prior <> 'Retry' OR NOT already_used THEN
                RAISE EXCEPTION 'Policy replay without a matching receipt';
            END IF;
            RETURN QUERY SELECT 'Admit'::decision, previous.admit_time;
            RETURN;
        ELSIF action <> 'Admit' THEN
            RETURN QUERY SELECT action, NULL::timestamptz;
            RETURN;
        ELSIF prior <> 'Fresh' OR already_used THEN
            RAISE EXCEPTION 'Policy attempted a duplicate admission';
        END IF;

        BEGIN
            INSERT INTO admission (ticket_uid, tenant_uid, scanner_uid, request_id)
            VALUES (target, actor.tenant_uid, actor.uid, key)
            ON CONFLICT (tenant_uid, request_id) DO NOTHING
            RETURNING admission.admit_time INTO admit_time;
            IF NOT FOUND THEN
                -- Another ticket won this request ID. Reclassify its immutable
                -- receipt against our intent under a fresh statement snapshot.
                CONTINUE;
            END IF;
            INSERT INTO admission_audit (ticket_uid) VALUES (target);
            INSERT INTO admission_outbox (ticket_uid) VALUES (target);
            IF validate_only THEN
                RAISE SQLSTATE 'BG001' USING MESSAGE = 'Discard validated writes';
            END IF;
        EXCEPTION WHEN SQLSTATE 'BG001' THEN
            admit_time := NULL;
        END;
        outcome := action;
        RETURN NEXT;
        RETURN;
    END LOOP;
    RAISE EXCEPTION 'Request conflict without a visible receipt';
END
$$;
REVOKE ALL ON FUNCTION admit_ticket(text, text, boolean) FROM PUBLIC;
GRANT USAGE ON SCHEMA gate TO gate_client;
GRANT EXECUTE ON FUNCTION admit_ticket(text, text, boolean) TO gate_client;
RESET ROLE;
RESET search_path;

-- The projection row is both the consumer effect and its deduplication key.
-- Delivery acknowledgments can be lost without increasing the count twice.
CREATE FUNCTION gate.project_admission(event_id uuid) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, gate, pg_temp AS $$
BEGIN
    INSERT INTO entrance_projection (event_uid, ticket_uid)
    SELECT uid, ticket_uid FROM admission_outbox WHERE uid = event_id
    ON CONFLICT (event_uid) DO NOTHING;
    IF FOUND THEN
        RETURN true;
    END IF;
    IF NOT EXISTS (SELECT FROM entrance_projection WHERE event_uid = event_id) THEN
        RAISE EXCEPTION 'Unknown admission event';
    END IF;
    RETURN false;
END
$$;
REVOKE ALL ON FUNCTION gate.project_admission(uuid) FROM PUBLIC;
