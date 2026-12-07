use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt::Write,
};

use serde::Deserialize;

use crate::{config::Profile, percent_encode};

#[derive(Clone, Copy, Default)]
pub struct Rates {
    pub transmit: Option<f64>,
    pub receive: Option<f64>,
}

type Interface<'a> = (&'a str, &'a str);
pub type Traffic<'a> = BTreeMap<Interface<'a>, Rates>;

#[derive(Deserialize)]
struct QueryResponse {
    status: String,
    error: Option<String>,
    data: Option<QueryData>,
    #[serde(default)]
    warnings: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueryData {
    result_type: String,
    result: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    metric: BTreeMap<String, String>,
    value: (f64, String),
}

pub fn fetch<'a>(
    profile: &Profile,
    interfaces: &BTreeSet<Interface<'a>>,
    time: f64,
) -> Result<Traffic<'a>, Box<dyn Error>> {
    let mut traffic: Traffic<'_> = interfaces
        .iter()
        .map(|&key| (key, Rates::default()))
        .collect();

    // Bound the size and nesting depth of the PromQL expression on large maps.
    let interfaces: Vec<_> = interfaces.iter().copied().collect();
    for batch in interfaces.chunks(64) {
        for (counter, direction) in [
            (&profile.transmit_counter_name, "transmit"),
            (&profile.receive_counter_name, "receive"),
        ] {
            let expression = batch
                .iter()
                .map(|&(instance, device)| selector(profile, counter, instance, device))
                .collect::<Vec<_>>()
                .join(" or ");
            let samples = query(profile, &expression, time)
                .map_err(|error| format!("{direction} counter {counter:?}: {error}"))?;
            let mut seen = BTreeSet::new();
            for sample in &samples {
                let (Some(instance), Some(device)) = (
                    sample.metric.get(&profile.instance_label_name),
                    sample.metric.get(&profile.device_label_name),
                ) else {
                    continue;
                };
                let key = (instance.as_str(), device.as_str());
                let Ok(index) = batch.binary_search_by(|candidate| candidate.cmp(&key)) else {
                    continue;
                };
                let key = batch[index];
                let rates = traffic.get_mut(&key).unwrap();
                let rate = seen
                    .insert(key)
                    .then(|| sample.value.1.parse::<f64>().ok())
                    .flatten()
                    .map(|rate| rate * profile.bit_factor)
                    .filter(|rate| rate.is_finite() && *rate >= 0.0);
                if direction == "transmit" {
                    rates.transmit = rate;
                } else {
                    rates.receive = rate;
                }
            }
        }
    }
    Ok(traffic)
}

fn selector(profile: &Profile, counter: &str, instance: &str, device: &str) -> String {
    let job = profile
        .job
        .as_deref()
        .map(|job| format!(",job={}", quote(job)))
        .unwrap_or_default();
    format!(
        "rate({{__name__={},{}={},{}={}{job}}}[5m])",
        quote(counter),
        profile.instance_label_name,
        quote(instance),
        profile.device_label_name,
        quote(device),
    )
}

fn quote(value: &str) -> String {
    let mut escaped = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' | '\\' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            ch if ch.is_ascii_control() => write!(escaped, "\\x{:02x}", ch as u8).unwrap(),
            ch => escaped.push(ch),
        }
    }
    escaped.push('"');
    escaped
}

fn query(profile: &Profile, expression: &str, time: f64) -> Result<Vec<Sample>, Box<dyn Error>> {
    let url = format!(
        "{}/api/v1/query",
        profile.prometheus_endpoint.trim_end_matches('/')
    );
    let body = format!(
        "query={}&time={time}",
        percent_encode(expression.as_bytes())
    );
    let response = minreq::post(url)
        .with_header("Content-Type", "application/x-www-form-urlencoded")
        .with_timeout(15)
        .with_body(body)
        .send()?;
    let status = response.status_code;
    let parsed = response.json::<QueryResponse>();
    if !(200..300).contains(&status) {
        let error = parsed
            .ok()
            .and_then(|response| response.error)
            .unwrap_or(response.reason_phrase);
        return Err(format!("Prometheus HTTP {status}: {error}").into());
    }
    let parsed = parsed?;
    if parsed.status != "success" {
        return Err(parsed.error.unwrap_or(parsed.status).into());
    }
    for warning in parsed.warnings {
        eprintln!("warning from Prometheus: {warning}");
    }
    let Some(data) = parsed.data.filter(|data| data.result_type == "vector") else {
        return Err("Prometheus did not return an instant vector".into());
    };
    Ok(data.result)
}
