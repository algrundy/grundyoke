# Governs publication of dataset revisions (snapshots) by CPM's writer.
#
# CPM resolves every argument from its own records before calling decide:
# the definition's status, the pinned cycle, source digest, and normalizer
# revision. Callers cannot assert them. History is append-only: a revision is
# never replaced or deleted, and CPM's schema refuses such writes as well.
def decide(actor, operation, definition_status, scope, source_sha256, normalizer, full_requested, full_granted):
    if actor not in ("human", "wallace", "mcp_client"):
        return (False, "unrecognized local actor")
    if operation != "append":
        return (False, "dataset history is append-only; %s is not permitted" % operation)
    if definition_status != "validated":
        return (False, "publication requires a table definition that passed validation")
    if not scope:
        return (False, "publication requires a pinned cycle")
    if len(source_sha256) != 64:
        return (False, "publication requires a pinned source SHA-256")
    if not normalizer:
        return (False, "publication requires a pinned normalizer revision")
    if full_requested and not full_granted:
        return (False, "full publication requires the operator's --allow-full-import grant")
    return (True, "append of a validated definition from a pinned source and normalizer")
