def decide(actor, effect, full_requested, full_granted):
    if actor not in ("human", "wallace", "mcp_client"):
        return (False, "unrecognized local actor")
    if effect == "write_notes":
        return (actor in ("human", "wallace"), "only humans and Wallace can append notes to their thread")
    if effect not in ("network_read", "retain_source", "read_source", "record_evidence", "write_dataset", "read_records"):
        return (False, "capability effect is outside the local source policy")
    if full_requested and not full_granted:
        return (False, "full import requires the operator's --allow-full-import grant")
    return (True, "allowed by the local source policy")
