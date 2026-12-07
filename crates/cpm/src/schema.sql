CREATE TABLE IF NOT EXISTS policies (
    sha256 TEXT PRIMARY KEY,
    source TEXT NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS runs (
    id INTEGER PRIMARY KEY,
    actor TEXT NOT NULL,
    objective TEXT NOT NULL,
    full_granted INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'running',
    result TEXT,
    started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    finished_at TEXT
) STRICT;

CREATE TABLE IF NOT EXISTS attempts (
    id INTEGER PRIMARY KEY,
    run_id INTEGER NOT NULL REFERENCES runs(id),
    capability TEXT NOT NULL,
    version TEXT NOT NULL,
    arguments TEXT NOT NULL,
    effect TEXT NOT NULL,
    policy_sha256 TEXT REFERENCES policies(sha256),
    decision TEXT,
    status TEXT NOT NULL DEFAULT 'running',
    output TEXT,
    started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    finished_at TEXT
) STRICT;

CREATE INDEX IF NOT EXISTS attempts_by_run ON attempts(run_id, id);

-- Content-addressed bytes kept under <state>/artifacts/<algorithm>/<hex>.
-- `digest` is written ALGORITHM:HEX so the algorithm travels with the value.
CREATE TABLE IF NOT EXISTS artifacts (
    digest TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL,
    origin TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

-- Signed Vact releases an operator has registered. A release is immutable:
-- the same component and version cannot be registered with other bytes.
CREATE TABLE IF NOT EXISTS component_releases (
    id INTEGER PRIMARY KEY,
    component_id TEXT NOT NULL,
    version TEXT NOT NULL,
    tool TEXT NOT NULL,
    abi TEXT NOT NULL,
    effect TEXT NOT NULL,
    descriptor_digest TEXT NOT NULL REFERENCES artifacts(digest),
    artifact_digest TEXT NOT NULL REFERENCES artifacts(digest),
    wit_digest TEXT NOT NULL REFERENCES artifacts(digest),
    signing_key_id TEXT NOT NULL,
    signing_public_key TEXT NOT NULL,
    release TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'approved',
    approved_by TEXT NOT NULL,
    approved_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (component_id, version)
) STRICT;

CREATE INDEX IF NOT EXISTS component_releases_by_tool ON component_releases(tool, id);

-- One row per admitted component call. CPM pins the release and input at
-- admission; the remaining columns are filled when the call starts and ends.
-- A completed row together with its outputs is the call's receipt.
CREATE TABLE IF NOT EXISTS component_calls (
    attempt_id INTEGER PRIMARY KEY REFERENCES attempts(id),
    release_id INTEGER NOT NULL REFERENCES component_releases(id),
    input_digest TEXT NOT NULL REFERENCES artifacts(digest),
    input_bytes INTEGER NOT NULL,
    input_contract TEXT NOT NULL,
    admitted_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    -- Slot tenure: taken while the slot is held, so concurrent tenures never
    -- exceed the execution slots. finished_at is the completion commit.
    started_at TEXT,
    released_at TEXT,
    finished_at TEXT,
    active_at_start INTEGER,
    compiled_cache TEXT,
    fuel_consumed INTEGER,
    limits TEXT,
    failure_code TEXT
) STRICT;

CREATE TABLE IF NOT EXISTS component_outputs (
    attempt_id INTEGER NOT NULL REFERENCES component_calls(attempt_id),
    ordinal INTEGER NOT NULL,
    contract TEXT NOT NULL,
    digest TEXT NOT NULL REFERENCES artifacts(digest),
    bytes INTEGER NOT NULL,
    emitted_records INTEGER NOT NULL,
    PRIMARY KEY (attempt_id, ordinal)
) STRICT;

CREATE TABLE IF NOT EXISTS service_bindings (
    id INTEGER PRIMARY KEY,
    tool TEXT NOT NULL,
    version TEXT NOT NULL,
    config_digest TEXT NOT NULL,
    config TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'approved',
    UNIQUE (tool, version)
) STRICT;

CREATE TABLE IF NOT EXISTS service_calls (
    attempt_id INTEGER PRIMARY KEY REFERENCES attempts(id),
    binding_id INTEGER NOT NULL REFERENCES service_bindings(id),
    input_digest TEXT NOT NULL REFERENCES artifacts(digest),
    idempotency_key TEXT NOT NULL
) STRICT;
