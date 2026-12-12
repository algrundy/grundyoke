-- Retained archives. `dataset` is added in place to states created before
-- Committee Master support; those rows are individual contributions.
CREATE TABLE IF NOT EXISTS fec_sources (
    dataset TEXT NOT NULL DEFAULT 'individual_contributions',
    cycle INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    url TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    member TEXT NOT NULL,
    PRIMARY KEY (cycle, sha256)
) STRICT;

CREATE TABLE IF NOT EXISTS fec_imports (
    id INTEGER PRIMARY KEY,
    cycle INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    component_sha256 TEXT NOT NULL,
    limit_key INTEGER NOT NULL,
    rows INTEGER NOT NULL,
    UNIQUE (cycle, sha256, component_sha256, limit_key),
    FOREIGN KEY (cycle, sha256) REFERENCES fec_sources(cycle, sha256)
) STRICT;

CREATE TABLE IF NOT EXISTS fec_indiv (
    import_id INTEGER NOT NULL REFERENCES fec_imports(id),
    source_line INTEGER NOT NULL,
    amount_cents INTEGER,
    cmte_id TEXT NOT NULL,
    amndt_ind TEXT NOT NULL,
    rpt_tp TEXT NOT NULL,
    transaction_pgi TEXT NOT NULL,
    image_num TEXT NOT NULL,
    transaction_tp TEXT NOT NULL,
    entity_tp TEXT NOT NULL,
    name TEXT NOT NULL,
    city TEXT NOT NULL,
    state TEXT NOT NULL,
    zip_code TEXT NOT NULL,
    employer TEXT NOT NULL,
    occupation TEXT NOT NULL,
    transaction_dt TEXT NOT NULL,
    transaction_amt TEXT NOT NULL,
    other_id TEXT NOT NULL,
    tran_id TEXT NOT NULL,
    file_num TEXT NOT NULL,
    memo_cd TEXT NOT NULL,
    memo_text TEXT NOT NULL,
    sub_id TEXT NOT NULL,
    PRIMARY KEY (import_id, source_line)
) WITHOUT ROWID, STRICT;

-- One retrieval of a dataset's official description page and header file.
-- The bytes are CPM artifacts; definitions cite them by digest.
CREATE TABLE IF NOT EXISTS fec_documentation (
    id INTEGER PRIMARY KEY,
    dataset TEXT NOT NULL,
    description_url TEXT NOT NULL,
    description_digest TEXT NOT NULL REFERENCES artifacts(digest),
    header_url TEXT NOT NULL,
    header_digest TEXT NOT NULL REFERENCES artifacts(digest),
    fields INTEGER NOT NULL,
    retrieved_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (dataset, description_digest, header_digest)
) STRICT;
