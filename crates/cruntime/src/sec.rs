//! Bounded access to SEC EDGAR XBRL Company Concept responses.

use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use sact::{FieldType, SecCompanyConceptArgs, table::measure};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

const MAX_RESPONSE: u64 = 8 * 1024 * 1024;
const MAX_OBSERVATIONS: usize = 20;
const REQUEST_SPACING: Duration = Duration::from_millis(250);
static LAST_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

pub struct FetchedConcept {
    pub url: String,
    pub bytes: Vec<u8>,
    pub result: ConceptResult,
}

#[derive(Deserialize)]
struct Response {
    cik: u64,
    #[serde(rename = "entityName")]
    entity_name: String,
    taxonomy: String,
    tag: String,
    units: std::collections::BTreeMap<String, Vec<Fact>>,
}

#[derive(Deserialize)]
struct Fact {
    start: Option<String>,
    end: String,
    val: Box<RawValue>,
    accn: String,
    filed: String,
    form: String,
}

#[derive(Serialize)]
pub struct ConceptResult {
    cik: u64,
    entity_name: String,
    taxonomy: String,
    concept: String,
    unit: String,
    matched: usize,
    observations: Vec<Observation>,
}

#[derive(Serialize)]
struct Observation {
    value: String,
    period_start: Option<String>,
    period_end: String,
    accession: String,
    filing_index: String,
    filed: String,
    form: String,
    json_pointer: String,
}

pub fn fetch(args: SecCompanyConceptArgs) -> Result<FetchedConcept> {
    ensure!(
        (1..=9_999_999_999).contains(&args.cik),
        "provide a valid SEC CIK"
    );
    for (label, part) in [
        ("taxonomy", &args.taxonomy),
        ("concept", &args.concept),
        ("unit", &args.unit),
    ] {
        ensure!(
            !part.is_empty()
                && part.len() <= 200
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte)),
            "invalid SEC {label}"
        );
    }
    check_date(&args.period_end)?;
    if let Some(start) = &args.period_start {
        check_date(start)?;
        ensure!(start <= &args.period_end, "period start follows period end");
    }
    let url = format!(
        "https://data.sec.gov/api/xbrl/companyconcept/CIK{:010}/{}/{}.json",
        args.cik, args.taxonomy, args.concept
    );
    let user_agent = std::env::var("SEC_USER_AGENT")
        .context("set SEC_USER_AGENT to your SEC request identity with a contact address")?;
    ensure!(!user_agent.trim().is_empty(), "SEC_USER_AGENT is empty");
    let client = Client::builder()
        .user_agent(user_agent)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?;
    {
        let mut previous = LAST_REQUEST
            .lock()
            .map_err(|_| anyhow::anyhow!("SEC request clock unavailable"))?;
        if let Some(at) = *previous {
            std::thread::sleep(REQUEST_SPACING.saturating_sub(at.elapsed()));
        }
        *previous = Some(Instant::now());
    }
    let response = client.get(&url).send()?.error_for_status()?;
    ensure!(
        response.status().is_success(),
        "SEC returned {}",
        response.status()
    );
    let mut bytes = Vec::new();
    response.take(MAX_RESPONSE + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_RESPONSE,
        "SEC response exceeds the size limit"
    );
    let result = select(&bytes, args)?;
    Ok(FetchedConcept { url, bytes, result })
}

fn check_date(value: &str) -> Result<()> {
    let parts: Vec<_> = value.split('-').collect();
    ensure!(
        parts.len() == 3
            && parts[0].len() == 4
            && parts[1].len() == 2
            && parts[2].len() == 2
            && measure(
                FieldType::DateMmddyyyy,
                &format!("{}{}{}", parts[1], parts[2], parts[0])
            )
            .is_some(),
        "invalid SEC date {value:?}; use YYYY-MM-DD"
    );
    Ok(())
}

fn select(bytes: &[u8], args: SecCompanyConceptArgs) -> Result<ConceptResult> {
    let data: Response =
        serde_json::from_slice(bytes).context("parse SEC Company Concept response")?;
    ensure!(
        data.cik == args.cik && data.taxonomy == args.taxonomy && data.tag == args.concept,
        "SEC response does not identify the requested issuer and concept"
    );
    let mut result = ConceptResult {
        cik: data.cik,
        entity_name: data.entity_name,
        taxonomy: data.taxonomy,
        concept: data.tag,
        unit: args.unit.clone(),
        matched: 0,
        observations: Vec::new(),
    };
    if let Some(facts) = data.units.get(&args.unit) {
        for (index, fact) in facts.iter().enumerate() {
            if fact.end != args.period_end
                || args
                    .period_start
                    .as_ref()
                    .is_some_and(|start| fact.start.as_ref() != Some(start))
                || args.form.as_ref().is_some_and(|form| fact.form != *form)
            {
                continue;
            }
            result.matched += 1;
            if result.observations.len() == MAX_OBSERVATIONS {
                continue;
            }
            let number = fact.val.get();
            ensure!(
                matches!(number.as_bytes().first(), Some(b'-' | b'0'..=b'9')),
                "SEC fact at {} is not numeric",
                index
            );
            let digits = fact.accn.replace('-', "");
            ensure!(
                digits.len() == 18 && digits.bytes().all(|byte| byte.is_ascii_digit()),
                "invalid SEC accession"
            );
            result.observations.push(Observation {
                value: number.to_owned(),
                period_start: fact.start.clone(),
                period_end: fact.end.clone(),
                accession: fact.accn.clone(),
                filing_index: format!(
                    "https://www.sec.gov/Archives/edgar/data/{}/{digits}/{}-index.htm",
                    args.cik, fact.accn
                ),
                filed: fact.filed.clone(),
                form: fact.form.clone(),
                json_pointer: format!("/units/{}/{index}/val", args.unit),
            });
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_the_period_and_preserves_the_number_and_its_pointer() -> Result<()> {
        let bytes = br#"{
            "cik":1043277,"entityName":"Example","taxonomy":"us-gaap","tag":"Revenue",
            "units":{"USD":[
                {"start":"2022-10-01","end":"2022-12-31","val":10,
                 "accn":"0001043277-23-000005","filed":"2023-02-17","form":"10-K"},
                {"start":"2022-01-01","end":"2022-12-31","val":9007199254740993.125,
                 "accn":"0001043277-23-000005","filed":"2023-02-17","form":"10-K"}
            ]}
        }"#;
        let result = select(
            bytes,
            SecCompanyConceptArgs {
                cik: 1043277,
                taxonomy: "us-gaap".into(),
                concept: "Revenue".into(),
                unit: "USD".into(),
                period_end: "2022-12-31".into(),
                period_start: Some("2022-01-01".into()),
                form: Some("10-K".into()),
            },
        )?;
        assert_eq!(result.matched, 1);
        assert_eq!(result.observations[0].json_pointer, "/units/USD/1/val");
        assert_eq!(result.observations[0].value, "9007199254740993.125");
        assert_eq!(result.observations[0].accession, "0001043277-23-000005");
        Ok(())
    }
}
