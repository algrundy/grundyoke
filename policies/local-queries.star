# Governs read-only queries of published dataset revisions and saved results.
#
# CPM resolves every argument from its own records before calling decide:
# the kind of source (a published revision or a saved result), its status,
# the storage that holds its rows, the dialect of the executor that will run
# the statement, whether the whole result will be saved, and, when the
# source is joined through a recorded link, the status of the link's
# reference revision (empty without a link). Callers cannot assert them.
# The executor separately confines the statement to that one relation and
# bounds what it saves.
def decide(actor, effect, source_kind, source_status, storage_engine, dialect, saves_result, reference_status):
    if actor not in ("human", "wallace", "mcp_client"):
        return (False, "unrecognized local actor")
    if effect != "query_dataset":
        return (False, "only read-only dataset queries are governed here")
    if source_kind == "revision" and source_status != "published":
        return (False, "queries read only published revisions")
    if source_kind == "result" and source_status != "saved":
        return (False, "queries read only completely saved results")
    if source_kind not in ("revision", "result"):
        return (False, "unknown query source")
    if not storage_engine:
        return (False, "the source has no analytical storage to query")
    if reference_status and reference_status != "published":
        return (False, "a linked query reads only a published reference revision")
    if dialect not in ("duckdb",):
        return (False, "query dialect %s is not authorized by local policy" % dialect)
    what = source_kind
    if reference_status:
        what = "%s joined through a recorded link" % source_kind
    if saves_result:
        return (True, "read-only query of one %s, saving its bounded result" % what)
    return (True, "read-only query of one %s" % what)
