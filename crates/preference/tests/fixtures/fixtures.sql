-- Source of truth for the checked-in Parquet fixtures in this directory.
--
-- The .parquet files are committed. Tests only read them and never run this
-- file. To regenerate them after changing this file, run it from this
-- directory with any DuckDB:
--
--     cd crates/preference/tests/fixtures && duckdb < fixtures.sql
--
-- Every fixture uses the trace schema in docs/runbooks/components/preference.md.
-- Reference time T0 = 2026-12-01 00:00:00. Every test that uses decay sets
-- `now` to T0.

CREATE TABLE trace_schema (
    run_id       VARCHAR,
    seq          INTEGER,
    from_tool    VARCHAR,
    from_outcome VARCHAR,
    to_tool      VARCHAR,
    observed_at  TIMESTAMP,
    run_verdict  VARCHAR,
    run_cost     INTEGER,
    model_id     VARCHAR,
    env_id       VARCHAR,
    seed         BIGINT
);

-- thin.parquet: two observations of A:ok -> B, both in successful runs, plus
-- one run-start transition. Used for exploration under thin evidence, for
-- cold start (state Z:ok has no rows), and for determinism.
CREATE TABLE thin AS FROM trace_schema LIMIT 0;
INSERT INTO thin VALUES
    ('thin-1', 0, NULL, NULL,  'A', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-a', 'env-1', 101),
    ('thin-1', 1, 'A',  'ok',  'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-a', 'env-1', 101),
    ('thin-2', 0, 'A',  'ok',  'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-a', 'env-1', 102);
COPY thin TO 'thin.parquet' (FORMAT parquet);

-- decay.parquet: A:ok -> B observed 69 days before T0 and at T0, then once
-- one day after T0 (a future row when now = T0). run_cost is 4 throughout,
-- so with lambda = 1 each weight is scaled by 1/4.
CREATE TABLE decay AS FROM trace_schema LIMIT 0;
INSERT INTO decay VALUES
    ('decay-old',    1, 'A', 'ok', 'B', TIMESTAMP '2026-09-23 00:00:00', 'success', 4, 'model-a', 'env-1', 201),
    ('decay-now',    1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 4, 'model-a', 'env-1', 202),
    ('decay-future', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-02 00:00:00', 'success', 4, 'model-a', 'env-1', 203);
COPY decay TO 'decay.parquet' (FORMAT parquet);

-- verdicts.parquet: from A:ok, one successful run goes to B. Runs that fail,
-- are abandoned, or have no verdict all go to C, plus one failed run to B.
-- Expected with alpha 1: B = 2, C = 1.
CREATE TABLE verdicts AS FROM trace_schema LIMIT 0;
INSERT INTO verdicts VALUES
    ('v-success',   1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success',   3, 'model-a', 'env-1', 301),
    ('v-failure',   1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', 'failure',   3, 'model-a', 'env-1', 302),
    ('v-abandoned', 1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', 'abandoned', 3, 'model-a', 'env-1', 303),
    ('v-null',      1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', NULL,        3, 'model-a', 'env-1', 304),
    ('v-failure-b', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'failure',   3, 'model-a', 'env-1', 305);
COPY verdicts TO 'verdicts.parquet' (FORMAT parquet);

-- models.parquet: the same two A:ok -> B transitions under model-a and
-- model-b. model-b also has three A:ok -> C, and model-a has one A:ok -> C
-- in env-2.
--   model-a, all envs: B = 3, C = 2      model-a, env-1: B = 3, C = 1
--   pooled a + b, all envs: B = 5, C = 5
CREATE TABLE models AS FROM trace_schema LIMIT 0;
INSERT INTO models VALUES
    ('ma-1', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-a', 'env-1', 401),
    ('ma-2', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-a', 'env-1', 402),
    ('ma-3', 1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-a', 'env-2', 403),
    ('mb-1', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-b', 'env-1', 401),
    ('mb-2', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-b', 'env-1', 402),
    ('mb-3', 1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-b', 'env-1', 404),
    ('mb-4', 1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-b', 'env-1', 405),
    ('mb-5', 1, 'A', 'ok', 'C', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, 'model-b', 'env-1', 406);
COPY models TO 'models.parquet' (FORMAT parquet);

-- null_model.parquet: breaks the contract with a row that has no model_id.
-- Opening it must fail.
CREATE TABLE null_model AS FROM trace_schema LIMIT 0;
INSERT INTO null_model VALUES
    ('nm-1', 1, 'A', 'ok', 'B', TIMESTAMP '2026-12-01 00:00:00', 'success', 2, NULL, 'env-1', 501);
COPY null_model TO 'null_model.parquet' (FORMAT parquet);

-- Singleton start state for scripts/check-thread-memory.py.
COPY (SELECT * REPLACE ('dataset_catalog' AS to_tool, 'fixture' AS model_id),
      NULL::VARCHAR AS temperament_digest
      FROM read_parquet('thin.parquet') WHERE from_tool IS NULL)
TO 'temperament.parquet' (FORMAT PARQUET);
