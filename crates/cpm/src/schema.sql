CREATE TABLE IF NOT EXISTS policies (
    sha256 TEXT PRIMARY KEY,
    source TEXT NOT NULL
) STRICT;

-- Threads (decision 0018). A thread is a circuit of prompt runs: an
-- isolated investigation that orders its runs over time. Its title, labels,
-- and profile are read from its append-only events; nothing is overwritten.
CREATE TABLE IF NOT EXISTS threads (
    id INTEGER PRIMARY KEY,
    created_by TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE TABLE IF NOT EXISTS thread_events (
    id INTEGER PRIMARY KEY,
    thread_id INTEGER NOT NULL REFERENCES threads(id),
    actor TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('title', 'label_added', 'label_removed', 'profile')),
    -- The title, the label, or the profile's SHA-256.
    value TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE INDEX IF NOT EXISTS thread_events_by_thread ON thread_events(thread_id, kind, id);
CREATE TRIGGER IF NOT EXISTS thread_events_immutable BEFORE UPDATE ON thread_events
BEGIN SELECT RAISE(ABORT, 'thread events are immutable'); END;
CREATE TRIGGER IF NOT EXISTS thread_events_kept BEFORE DELETE ON thread_events
BEGIN SELECT RAISE(ABORT, 'thread events are kept'); END;

-- The configuration a prompt run is admitted under, by the SHA-256 of its
-- canonical JSON (sact::Profile).
CREATE TABLE IF NOT EXISTS profiles (
    sha256 TEXT PRIMARY KEY,
    document TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

-- Wallace's fixed instructions, by SHA-256, so a prompt run's model input
-- can be rebuilt.
CREATE TABLE IF NOT EXISTS preambles (
    sha256 TEXT PRIMARY KEY,
    source TEXT NOT NULL
) STRICT;

-- A run. A Wallace run is a prompt run: `objective` is its prompt, and the
-- thread, profile, model, and preamble columns record what it was admitted
-- under. They are NULL for operator runs and for runs recorded before
-- threads; `threads::migrate` adds them to older states.
CREATE TABLE IF NOT EXISTS runs (
    id INTEGER PRIMARY KEY,
    actor TEXT NOT NULL,
    objective TEXT NOT NULL,
    full_granted INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'running',
    result TEXT,
    started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    finished_at TEXT,
    thread_id INTEGER REFERENCES threads(id),
    profile_sha256 TEXT REFERENCES profiles(sha256),
    model TEXT,
    -- 1 when the submitter overrode the thread profile's model for this run.
    model_override INTEGER,
    preamble_sha256 TEXT REFERENCES preambles(sha256)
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
CREATE TABLE IF NOT EXISTS capability_sources (
    name TEXT PRIMARY KEY,
    kind TEXT NOT NULL DEFAULT 'directory' CHECK(kind='directory'),
    location TEXT NOT NULL,
    keyring TEXT NOT NULL,
    keyring_sha256 TEXT NOT NULL,
    auto_approve INTEGER NOT NULL CHECK(auto_approve IN (0,1)),
    trust_run INTEGER NOT NULL REFERENCES runs(id),
    added_run INTEGER NOT NULL REFERENCES runs(id),
    added_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    added_by TEXT NOT NULL DEFAULT 'operator',
    last_sync INTEGER REFERENCES runs(id)
) STRICT;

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
    approved_by TEXT,
    approved_at TEXT,
    source TEXT REFERENCES capability_sources(name),
    registered_by_attempt INTEGER REFERENCES attempts(id),
    index_digest TEXT,
    signing_key_name TEXT,
    registered_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK(status!='staged' OR (approved_at IS NULL AND approved_by IS NULL AND source IS NOT NULL)),
    CHECK(status!='approved' OR (approved_at IS NOT NULL AND approved_by IS NOT NULL)),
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

-- Historical: external Sact service bindings and calls (decision 0016
-- retired that path). Nothing writes these tables now. They are kept, and
-- still created, so recorded service attempts stay readable and inspect's
-- joins resolve in every state.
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

-- Dataset definitions, snapshots, and links (see datasets.rs).
--
-- A definition is immutable and identified by the SHA-256 of its canonical
-- JSON. It is "validated" while at least one recorded check passed; checks
-- are evidence, appended and never edited.
CREATE TABLE IF NOT EXISTS table_definitions (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    digest TEXT NOT NULL UNIQUE,
    definition TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE TABLE IF NOT EXISTS definition_checks (
    id INTEGER PRIMARY KEY,
    definition_id INTEGER NOT NULL REFERENCES table_definitions(id),
    attempt_id INTEGER NOT NULL REFERENCES attempts(id),
    -- The actor whose proposal was checked. Checks are deterministic code.
    proposed_by TEXT NOT NULL,
    -- Pinned inputs: documentation artifact digests and the profiled source.
    evidence TEXT NOT NULL,
    -- Per field: proposed claim, documented value, and measurement.
    results TEXT NOT NULL,
    passed INTEGER NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

-- A revision is one published snapshot of a table: its receipt. It is
-- written as 'staging' and sealed as 'published' in the same transaction,
-- so a failed publication leaves nothing behind.
CREATE TABLE IF NOT EXISTS dataset_revisions (
    id INTEGER PRIMARY KEY,
    definition_id INTEGER NOT NULL REFERENCES table_definitions(id),
    table_name TEXT NOT NULL,
    scope TEXT NOT NULL,
    source_sha256 TEXT NOT NULL,
    source_url TEXT NOT NULL,
    member TEXT NOT NULL,
    normalizer TEXT NOT NULL,
    -- Zero for a complete member; otherwise the sample's row limit.
    limit_key INTEGER NOT NULL,
    coverage TEXT NOT NULL,
    rows INTEGER,
    distinct_keys INTEGER,
    policy_sha256 TEXT NOT NULL REFERENCES policies(sha256),
    decision TEXT NOT NULL,
    attempt_id INTEGER NOT NULL REFERENCES attempts(id),
    status TEXT NOT NULL DEFAULT 'staging',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (definition_id, source_sha256, member, normalizer, limit_key)
) STRICT;

CREATE INDEX IF NOT EXISTS dataset_revisions_by_table ON dataset_revisions(table_name, scope, id);

-- Verbatim field values as a JSON array, in definition order. `key` repeats
-- the definition's key value so the unique index enforces it per revision.
CREATE TABLE IF NOT EXISTS dataset_rows (
    revision_id INTEGER NOT NULL REFERENCES dataset_revisions(id),
    source_line INTEGER NOT NULL,
    key TEXT,
    fields TEXT NOT NULL,
    PRIMARY KEY (revision_id, source_line)
) WITHOUT ROWID, STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS dataset_rows_by_key ON dataset_rows(revision_id, key);

CREATE TABLE IF NOT EXISTS dataset_storage (
    revision_id INTEGER PRIMARY KEY REFERENCES dataset_revisions(id),
    duckdb_table TEXT NOT NULL UNIQUE
) STRICT;

CREATE TRIGGER IF NOT EXISTS dataset_storage_immutable BEFORE UPDATE ON dataset_storage
BEGIN SELECT RAISE(ABORT, 'dataset storage references are immutable'); END;
CREATE TRIGGER IF NOT EXISTS dataset_storage_kept BEFORE DELETE ON dataset_storage
BEGIN SELECT RAISE(ABORT, 'dataset storage references are kept'); END;

-- A many-to-one link between two pinned revisions, with what its check
-- measured. `result_digest` covers the revision IDs and every joined pair of
-- source lines, so a later re-execution can show it is unchanged.
CREATE TABLE IF NOT EXISTS table_links (
    id INTEGER PRIMARY KEY,
    attempt_id INTEGER NOT NULL REFERENCES attempts(id),
    cardinality TEXT NOT NULL,
    left_revision INTEGER NOT NULL REFERENCES dataset_revisions(id),
    left_field TEXT NOT NULL,
    right_revision INTEGER NOT NULL REFERENCES dataset_revisions(id),
    right_field TEXT NOT NULL,
    left_rows INTEGER NOT NULL,
    matched INTEGER NOT NULL,
    unmatched INTEGER NOT NULL,
    empty INTEGER NOT NULL,
    right_rows INTEGER NOT NULL,
    right_distinct INTEGER NOT NULL,
    unmatched_keys TEXT NOT NULL,
    result_digest TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (left_revision, left_field, right_revision, right_field)
) STRICT;

-- History is append-only. These triggers make CPM's writer refuse any
-- change to recorded definitions, checks, links, and published revisions.
CREATE TRIGGER IF NOT EXISTS table_definitions_immutable BEFORE UPDATE ON table_definitions
BEGIN SELECT RAISE(ABORT, 'table definitions are immutable'); END;
CREATE TRIGGER IF NOT EXISTS table_definitions_kept BEFORE DELETE ON table_definitions
BEGIN SELECT RAISE(ABORT, 'table definitions are kept'); END;
CREATE TRIGGER IF NOT EXISTS definition_checks_immutable BEFORE UPDATE ON definition_checks
BEGIN SELECT RAISE(ABORT, 'definition checks are immutable'); END;
CREATE TRIGGER IF NOT EXISTS definition_checks_kept BEFORE DELETE ON definition_checks
BEGIN SELECT RAISE(ABORT, 'definition checks are kept'); END;
CREATE TRIGGER IF NOT EXISTS table_links_immutable BEFORE UPDATE ON table_links
BEGIN SELECT RAISE(ABORT, 'table links are immutable'); END;
CREATE TRIGGER IF NOT EXISTS table_links_kept BEFORE DELETE ON table_links
BEGIN SELECT RAISE(ABORT, 'table links are kept'); END;
CREATE TRIGGER IF NOT EXISTS dataset_revisions_staged BEFORE INSERT ON dataset_revisions
WHEN NEW.status <> 'staging'
BEGIN SELECT RAISE(ABORT, 'a revision is written as staging'); END;
CREATE TRIGGER IF NOT EXISTS dataset_revisions_sealed BEFORE UPDATE ON dataset_revisions
WHEN OLD.status <> 'staging'
BEGIN SELECT RAISE(ABORT, 'dataset history is append-only: a published revision cannot change'); END;
CREATE TRIGGER IF NOT EXISTS dataset_revisions_kept BEFORE DELETE ON dataset_revisions
BEGIN SELECT RAISE(ABORT, 'dataset history is append-only: a revision cannot be deleted'); END;
CREATE TRIGGER IF NOT EXISTS dataset_rows_staging_only BEFORE INSERT ON dataset_rows
WHEN (SELECT status FROM dataset_revisions WHERE id = NEW.revision_id) IS NOT 'staging'
BEGIN SELECT RAISE(ABORT, 'rows can be added only while their revision is written'); END;
CREATE TRIGGER IF NOT EXISTS dataset_rows_immutable BEFORE UPDATE ON dataset_rows
BEGIN SELECT RAISE(ABORT, 'dataset history is append-only: rows cannot change'); END;
CREATE TRIGGER IF NOT EXISTS dataset_rows_kept BEFORE DELETE ON dataset_rows
BEGIN SELECT RAISE(ABORT, 'dataset history is append-only: rows cannot be deleted'); END;

-- A query result kept in full: a Parquet artifact with the statement that
-- produced it and the source it read. Exactly one of source_revision and
-- source_result is set. `source_link` is the recorded link the source was
-- joined through, if any (decision 0019; added to older states by
-- `results::migrate`). `coverage_note` carries the source's coverage, so a
-- result derived from a prefix sample says so. Append-only.
CREATE TABLE IF NOT EXISTS query_results (
    id INTEGER PRIMARY KEY,
    attempt_id INTEGER NOT NULL UNIQUE REFERENCES attempts(id),
    digest TEXT NOT NULL REFERENCES artifacts(digest),
    rows INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    columns TEXT NOT NULL,
    dialect TEXT NOT NULL,
    sql TEXT NOT NULL,
    sql_sha256 TEXT NOT NULL,
    source_revision INTEGER REFERENCES dataset_revisions(id),
    source_result INTEGER REFERENCES query_results(id),
    source_link INTEGER REFERENCES table_links(id),
    coverage_note TEXT NOT NULL,
    label TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    source_thread INTEGER REFERENCES threads(id),
    snapshot_at TEXT,
    CHECK ((source_revision IS NOT NULL) + (source_result IS NOT NULL) + (source_thread IS NOT NULL) = 1),
    CHECK ((source_thread IS NULL) = (snapshot_at IS NULL))
) STRICT;

-- A named statement, saved from a dataset_query attempt that ran it. Saving
-- a name again adds a version. Append-only.
CREATE TABLE IF NOT EXISTS saved_queries (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    dialect TEXT NOT NULL,
    sql TEXT NOT NULL,
    sql_sha256 TEXT NOT NULL,
    description TEXT,
    from_attempt INTEGER NOT NULL REFERENCES attempts(id),
    saved_by_attempt INTEGER NOT NULL REFERENCES attempts(id),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (name, version)
) STRICT;

CREATE TRIGGER IF NOT EXISTS query_results_immutable BEFORE UPDATE ON query_results
BEGIN SELECT RAISE(ABORT, 'saved query results are immutable'); END;
CREATE TRIGGER IF NOT EXISTS query_results_kept BEFORE DELETE ON query_results
BEGIN SELECT RAISE(ABORT, 'saved query results are kept'); END;
CREATE TRIGGER IF NOT EXISTS saved_queries_immutable BEFORE UPDATE ON saved_queries
BEGIN SELECT RAISE(ABORT, 'saved queries are immutable'); END;
CREATE TRIGGER IF NOT EXISTS saved_queries_kept BEFORE DELETE ON saved_queries
BEGIN SELECT RAISE(ABORT, 'saved queries are kept'); END;

-- Admission artifacts survive later profile, notepad and timeline changes.
CREATE TABLE IF NOT EXISTS prompt_inputs (
    run_id INTEGER PRIMARY KEY REFERENCES runs(id),
    rerun_of INTEGER REFERENCES prompt_inputs(run_id),
    context TEXT NOT NULL,
    context_digest TEXT NOT NULL,
    temperament TEXT NOT NULL,
    temperament_digest TEXT NOT NULL,
    style_digest TEXT
) STRICT;
CREATE TRIGGER IF NOT EXISTS inputs_immutable BEFORE UPDATE ON prompt_inputs
BEGIN SELECT RAISE(ABORT, 'immutable prompt input'); END;
CREATE TRIGGER IF NOT EXISTS inputs_kept BEFORE DELETE ON prompt_inputs
BEGIN SELECT RAISE(ABORT, 'prompt inputs are kept'); END;

CREATE TABLE IF NOT EXISTS thread_notes (
    id INTEGER PRIMARY KEY,
    thread_id INTEGER NOT NULL REFERENCES threads(id),
    author TEXT NOT NULL CHECK(author IN ('human','wallace')),
    text TEXT NOT NULL,
    cited_run INTEGER REFERENCES runs(id),
    supersedes INTEGER UNIQUE REFERENCES thread_notes(id),
    attempt_id INTEGER UNIQUE REFERENCES attempts(id),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK ((author='human') = (attempt_id IS NULL))
) STRICT;
CREATE INDEX IF NOT EXISTS notes_by_thread ON thread_notes(thread_id,id);
CREATE TRIGGER IF NOT EXISTS notes_immutable BEFORE UPDATE ON thread_notes
BEGIN SELECT RAISE(ABORT, 'immutable thread note'); END;
CREATE TRIGGER IF NOT EXISTS notes_kept BEFORE DELETE ON thread_notes
BEGIN SELECT RAISE(ABORT, 'thread notes are kept'); END;

CREATE TABLE IF NOT EXISTS tool_choices (
    run_id INTEGER NOT NULL REFERENCES prompt_inputs(run_id),
    turn INTEGER NOT NULL,
    decision TEXT NOT NULL,
    PRIMARY KEY(run_id, turn)
) STRICT;
CREATE TRIGGER IF NOT EXISTS choices_immutable BEFORE UPDATE ON tool_choices
BEGIN SELECT RAISE(ABORT,'tool choices are immutable'); END;
CREATE TRIGGER IF NOT EXISTS choices_kept BEFORE DELETE ON tool_choices
BEGIN SELECT RAISE(ABORT,'tool choices are kept'); END;

-- What the model reported for each of a run's turns (decision 0034, D4).
-- NULL means the provider did not report it, never zero.
CREATE TABLE IF NOT EXISTS model_turns (
    run_id INTEGER NOT NULL REFERENCES runs(id),
    turn INTEGER NOT NULL,
    input_tokens INTEGER,
    output_tokens INTEGER,
    finish_reason TEXT,
    recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY(run_id, turn)
) STRICT;
CREATE TRIGGER IF NOT EXISTS turns_immutable BEFORE UPDATE ON model_turns
BEGIN SELECT RAISE(ABORT, 'model turns are immutable'); END;
CREATE TRIGGER IF NOT EXISTS turns_kept BEFORE DELETE ON model_turns
BEGIN SELECT RAISE(ABORT, 'model turns are kept'); END;

CREATE TRIGGER IF NOT EXISTS protect_prompt_objective
BEFORE UPDATE OF objective ON runs WHEN NEW.objective IS NOT OLD.objective
AND EXISTS (SELECT 1 FROM prompt_inputs WHERE run_id=OLD.id)
BEGIN SELECT RAISE(ABORT, 'recorded prompt is immutable'); END;

-- Whole-dataset publications awaiting or holding the operator's decision
-- (decision 0034, D1b). Decisions are a log: the latest one counts.
CREATE TABLE IF NOT EXISTS import_requests (
    id INTEGER PRIMARY KEY,
    attempt_id INTEGER NOT NULL REFERENCES attempts(id),
    definition_id INTEGER NOT NULL,
    dataset TEXT NOT NULL,
    scope TEXT NOT NULL,
    source_sha256 TEXT NOT NULL,
    member TEXT NOT NULL,
    normalizer TEXT NOT NULL,
    archive_bytes INTEGER NOT NULL,
    member_bytes INTEGER NOT NULL,
    requested_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) STRICT;
CREATE TRIGGER IF NOT EXISTS import_requests_immutable BEFORE UPDATE ON import_requests
BEGIN SELECT RAISE(ABORT, 'import requests are immutable'); END;
CREATE TRIGGER IF NOT EXISTS import_requests_kept BEFORE DELETE ON import_requests
BEGIN SELECT RAISE(ABORT, 'import requests are kept'); END;

CREATE TABLE IF NOT EXISTS import_decisions (
    id INTEGER PRIMARY KEY,
    request_id INTEGER NOT NULL REFERENCES import_requests(id),
    approved INTEGER NOT NULL,
    decided_by TEXT NOT NULL CHECK (decided_by = 'human'),
    decided_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) STRICT;
CREATE TRIGGER IF NOT EXISTS import_decisions_immutable BEFORE UPDATE ON import_decisions
BEGIN SELECT RAISE(ABORT, 'import decisions are immutable'); END;
CREATE TRIGGER IF NOT EXISTS import_decisions_kept BEFORE DELETE ON import_decisions
BEGIN SELECT RAISE(ABORT, 'import decisions are kept'); END;

-- Runs started with nobody watching, and the budget each was given (D1c).
CREATE TABLE IF NOT EXISTS unattended_runs (
    run_id INTEGER PRIMARY KEY REFERENCES runs(id),
    budget_bytes INTEGER NOT NULL
) STRICT;
CREATE TRIGGER IF NOT EXISTS unattended_immutable BEFORE UPDATE ON unattended_runs
BEGIN SELECT RAISE(ABORT, 'a run''s attendance is immutable'); END;
CREATE TRIGGER IF NOT EXISTS unattended_kept BEFORE DELETE ON unattended_runs
BEGIN SELECT RAISE(ABORT, 'a run''s attendance is kept'); END;

-- Older tool results a run shortened before sending them again (D4c).
CREATE TABLE IF NOT EXISTS context_cuts (
    run_id INTEGER NOT NULL REFERENCES runs(id),
    attempt_id INTEGER NOT NULL REFERENCES attempts(id),
    turn INTEGER NOT NULL,
    before_chars INTEGER NOT NULL,
    after_chars INTEGER NOT NULL,
    PRIMARY KEY(run_id, attempt_id)
) STRICT;
CREATE TRIGGER IF NOT EXISTS cuts_immutable BEFORE UPDATE ON context_cuts
BEGIN SELECT RAISE(ABORT, 'context cuts are immutable'); END;
CREATE TRIGGER IF NOT EXISTS cuts_kept BEFORE DELETE ON context_cuts
BEGIN SELECT RAISE(ABORT, 'context cuts are kept'); END;
