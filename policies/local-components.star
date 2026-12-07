# Local policy for operator-registered Vact component releases.
# CPM evaluates it before admitting each call and records its digest.
def decide(actor, effect, release_status):
    if actor not in ("human", "wallace", "mcp_client"):
        return (False, "unrecognized local actor")
    if release_status != "approved":
        return (False, "component release is not operator-approved")
    if effect != "derive_artifact":
        return (False, "component effect is outside the local component slice")
    return (True, "approved release may derive a new artifact from a pinned input")
