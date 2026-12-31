# Decides whether one full publication of a dataset may run (decision 0034,
# D1b and D1c). CPM resolves every argument from its own records: how the
# process was started, the operator's recorded decision on this exact import
# ("", "approved" or "refused"), whether the run is unattended, the retained
# member's size, and the budget set for unattended work. A model or a source
# can assert none of them.
def decide(actor, server_grant, decision, unattended, member_bytes, budget_bytes):
    if actor not in ("human", "wallace", "mcp_client"):
        return (False, "unrecognized local actor")
    if decision == "refused":
        return (False, "the operator refused this import")
    if server_grant:
        return (True, "the operator's --allow-full-import grant")
    if decision == "approved":
        return (True, "approved by the operator")
    if unattended and member_bytes <= budget_bytes:
        return (True, "within the unattended budget")
    if unattended:
        return (False, "over the unattended budget, so it needs the operator's approval")
    return (False, "full publication needs the operator's approval")
