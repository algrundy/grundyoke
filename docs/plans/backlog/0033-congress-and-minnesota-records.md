# 0033 — Congressional votes and Minnesota public records

- Status: **backlog.** Requested by the lead, 2026-12-30. No code.
- Owner: unassigned.

## Objective

Wallace can acquire and query congressional roll-call votes and Minnesota public records, with receipts, and join them to campaign finance data.

## What blocks it

[0030](../../decisions/0030-source-capabilities-leave-grundyoke.md) is accepted: no new source-specific code enters Grundyoke. Each source is a component in `grundy-barn`, and two pieces it needs are not built ([plan 0024](../active/0024-source-capabilities-leave.md)):

- **3a:** declared parameters and host-performed fetch.
- **4:** definition and publication that are not keyed to FEC. Without it, fetched rows cannot become tables.

## What the lead asked for (2026-12-30)

Local election finance, state voting records, disclosures of politicians' financial interests, business records, state funding to organizations (such as special-needs providers), federal FOIA requests published online, and anything else that fits.

## Sources

Looked up 2026-12-30 from search results and a few pages. No data was downloaded; formats and terms are mostly unchecked.

| Need | Source | Access and limits |
|---|---|---|
| State election finance | [Campaign Finance Board](https://cfb.mn.gov/citizen-resources/self-help/education-and-tools/exploring-and-using-board-data) | CSV from 2010 |
| Local election finance | [Board's list of local report pages](https://cfb.mn.gov/reports-and-data/searches-and-lists/other-reports-and-lists/local-campaign-finance-reports); county auditor, city, town and school clerks hold the filings (Chapter 211A) | Per jurisdiction, often documents, not tables. Needs extraction and likely OCR (plan 0008) |
| Financial interests, state and county officials | Board [economic interest statements](https://cfb.mn.gov/citizen-resources/board-programs/overview/government-officials-disclosure) | Web pages per agency, including Crow Wing commissioners; no bulk file found |
| Financial interests, Congress | [House Clerk](https://disclosures-clerk.house.gov/FinancialDisclosure/ViewReport) yearly index and PDFs; Senate eFD | House index is a ZIP of XML; reports are PDFs |
| State votes | [House roll calls](https://www.house.mn.gov/votes/getvotes.asp); [LegiScan datasets](https://www.legiscan.com/datasets) | LegiScan: CSV or JSON, CC BY 4.0, covers both chambers' bills and votes |
| Congressional votes | [Voteview](https://voteview.com/static/data/out/votes/HSall_votes.csv); [Congress.gov API](https://github.com/LibraryOfCongress/api.congress.gov) | Voteview: plain CSV. Congress.gov: key |
| Business records | Secretary of State [bulk data](https://www.sos.mn.gov/media/5123/bulkrequestcorp_non-paying.pdf) | Free for journalists, researchers and non-commercial use, on a signed request; no republishing the database. UCC liens are sold |
| State payments, contracts, grants | [TransparencyMN](https://mn.gov/mmb/transparency-mn/contracts-grants.jsp) | Downloadable, updated nightly. Some payees are masked, and subsystem payments such as Medicaid may appear only as totals |
| Medicaid money by provider | [HHS open data](https://opendata.hhs.gov/), Medicaid Provider Spending by HCPCS | 2018–2024, by billing or servicing provider (NPI), code and month. Outpatient and professional claims only. Names need the NPI registry (not yet checked) |
| Nonprofits | [ProPublica Nonprofit Explorer](https://projects.propublica.org/nonprofits/) | Form 990s and some federal single audits |
| Federal FOIA | [MuckRock FOIA Log Explorer](https://www.muckrock.com/foi/logs/) | Requests from agency logs, searchable. What was asked, often not what was released |

Not yet researched: federal awards (USAspending), lobbying, court records, county spending and board minutes, property records.

## Suggested order

1. Voteview and the state Campaign Finance Board: plain CSV.
2. Medicaid provider spending with the NPI registry, then TransparencyMN: the route to special-needs funding.
3. Secretary of State bulk data (send the request early; it is a manual step).
4. Documents: local finance reports and financial disclosures, after OCR.
