wit_bindgen::generate!({ path: "wit", world: "fec-indiv" });

struct FecIndiv;

impl Guest for FecIndiv {
    fn normalize(lines: Vec<Vec<u8>>) -> Result<Vec<Contribution>, Malformed> {
        lines
            .iter()
            .enumerate()
            .map(|(offset, line)| {
                normalize(line).map_err(|reason| Malformed {
                    offset: offset as u32,
                    reason: reason.into(),
                })
            })
            .collect()
    }
}

fn normalize(line: &[u8]) -> Result<Contribution, &'static str> {
    let text = match std::str::from_utf8(line) {
        Ok(text) => std::borrow::Cow::Borrowed(text),
        Err(_) => {
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(line)
                .0
        }
    };
    let fields: Vec<String> = text.split('|').map(str::to_owned).collect();
    if fields.len() != 21 {
        return Err("expected 21 pipe-separated fields");
    }
    if fields[0].trim().is_empty() || fields[20].trim().is_empty() {
        return Err("missing CMTE_ID or SUB_ID");
    }
    let amount_cents = match fields[14].trim() {
        "" => None,
        value => Some(cents(value).ok_or("invalid TRANSACTION_AMT")?),
    };
    Ok(Contribution {
        fields,
        amount_cents,
    })
}

fn cents(text: &str) -> Option<i64> {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (dollars, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if !dollars.bytes().all(|b| b.is_ascii_digit())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 2
        || (dollars.is_empty() && fraction.is_empty())
    {
        return None;
    }
    let dollars = if dollars.is_empty() {
        0
    } else {
        dollars.parse::<i64>().ok()?
    };
    let fraction = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()? * 10,
        _ => fraction.parse::<i64>().ok()?,
    };
    let amount = dollars.checked_mul(100)?.checked_add(fraction)?;
    Some(if text.starts_with('-') {
        -amount
    } else {
        amount
    })
}

export!(FecIndiv);
