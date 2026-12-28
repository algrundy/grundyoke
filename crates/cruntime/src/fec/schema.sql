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
