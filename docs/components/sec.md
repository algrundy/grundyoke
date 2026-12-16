# SEC EDGAR Company Concept

`sec_company_concept` is a first structured SEC source for Wallace and the human CLI. It fetches a bounded public Company Concept response for an exact CIK, taxonomy, and tag, then selects observations by unit and period. The raw response is retained by digest. Each observation keeps its original numeric spelling, period, filing accession, filing index, and JSON pointer into the retained response. Distinct filings are returned as distinct observations.

SEC requests use the operator's declared request identity. Set `SEC_USER_AGENT` to your organization name and contact address as described in the [SEC access guidance](https://www.sec.gov/about/webmaster-frequently-asked-questions). The launcher passes that setting to the runtime. This source uses the public [EDGAR data API](https://www.sec.gov/search-filings/edgar-application-programming-interfaces).

```bash
./run-grundyoke.py
```

Ask Wallace for C.H. Robinson's `us-gaap:RevenueFromContractWithCustomerExcludingAssessedTax` in USD for the fiscal year 2022, with CIK `1043277`, period `2022-01-01` through `2022-12-31`, and form `10-K`. Ask for the filing accession and retained source digest. To inspect the same source through the Grundyoke CLI, call:

```bash
grundyoke call sec_company_concept '{"cik":1043277,"taxonomy":"us-gaap","concept":"RevenueFromContractWithCustomerExcludingAssessedTax","unit":"USD","period_start":"2022-01-01","period_end":"2022-12-31","form":"10-K"}'
grundyoke artifact get BLAKE3_DIGEST_FROM_RECEIPT
```

Use the accession when citing a filing and the JSON pointer when reproducing an observation from the retained API response. The API can carry a fact for the same fiscal period from several filed reports. The request and response preserve that distinction.

The live C.H. Robinson query returned 24,696,625,000 USD in original 10-K accession `0001043277-23-000005` and two later 10-K observations for the same period and value. All three pointers were read back from the retained JSON. Wallace returned the amount, accession, and digest through the earlier Godot desktop.

## Extraction and table inference

The next publication slice should retain one 10-K accession, use the existing Sact XBRL instance parser's model for facts, contexts, units, and locators, and publish validated columns through the current DuckDB writer. C.H. Robinson's 2022 filing is the regression case because Sact already verified its instance and fact counts. A narrative or table question can route the retained filing HTML or PDF to Vextract through a registered capability. Vextract already returns document structure, text spans, or page evidence, which Wallace can use as inputs to inference. Keep source interpretation and extraction with their owning capabilities and persist the approved result through CPM. [Sact registration](native-services.md)
