def decide(actor, effect, status):
    if actor not in ("human", "wallace", "mcp_client"):
        return (False, "unrecognized local actor")
    if status != "approved" or effect != "invoke_service":
        return (False, "external service invocation is outside the operator grant")
    return (True, "approved service may derive artifacts from a pinned input")
