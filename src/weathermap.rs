use std::collections::BTreeMap;

use serde::Serialize;

use crate::{
    config::{Icon, LabelPosition, LinkSpeed, Weathermap},
    prometheus::Traffic,
};

const DEFAULT_COLOR: &str = "#aaa";
const UNKNOWN_COLOR: &str = "#737373";

#[derive(Serialize)]
pub struct Snapshot<'a> {
    pub title: &'a str,
    pub nodes: BTreeMap<&'a str, Node<'a>>,
    pub links: Vec<Link<'a>>,
}

#[derive(Serialize)]
pub struct Node<'a> {
    pub icon: Icon,
    #[serde(skip)]
    pub x: f64,
    #[serde(skip)]
    pub y: f64,
    #[serde(skip)]
    pub size: f64,
    pub label: &'a str,
    #[serde(skip)]
    pub label_position: LabelPosition,
}

#[derive(Serialize)]
pub struct Link<'a> {
    pub source: &'a str,
    pub peer: &'a str,
    pub name: &'a str,
    pub speed: &'a LinkSpeed,
    #[serde(skip)]
    pub stroke_width: f64,
    pub tx: Direction<'a>,
    pub rx: Direction<'a>,
}

#[derive(Serialize)]
pub struct Direction<'a> {
    pub label: Option<String>,
    #[serde(skip)]
    pub color: &'a str,
}

impl<'a> Snapshot<'a> {
    pub fn new(map: &'a Weathermap, traffic: &Traffic<'_>) -> Self {
        let mut nodes = BTreeMap::new();
        let mut links = Vec::new();
        for (name, node) in &map.node {
            nodes.insert(
                name.as_str(),
                Node {
                    icon: node.icon,
                    x: node.x,
                    y: node.y,
                    size: node.size,
                    label: node.label.as_deref().unwrap_or(name),
                    label_position: node.label_position,
                },
            );
            for link in &node.link {
                let rates = traffic
                    .get(&(node.instance(name), link.name.as_str()))
                    .copied()
                    .unwrap_or_default();
                links.push(Link {
                    source: name,
                    peer: &link.peer,
                    name: &link.name,
                    speed: &link.link,
                    stroke_width: link.link.stroke_width(),
                    tx: Direction::new(map, rates.transmit),
                    rx: Direction::new(map, rates.receive),
                });
            }
        }
        Self {
            title: &map.title,
            nodes,
            links,
        }
    }
}

impl<'a> Direction<'a> {
    fn new(map: &'a Weathermap, bps: Option<f64>) -> Self {
        let color = match bps {
            Some(rate) => map
                .color_scale
                .iter()
                .rev()
                .find(|step| rate >= step.min)
                .map_or(DEFAULT_COLOR, |step| step.color.as_str()),
            None => UNKNOWN_COLOR,
        };
        Self {
            label: bps.map(format_rate),
            color,
        }
    }
}

fn format_rate(rate: f64) -> String {
    const PREFIXES: [&str; 21] = [
        "q", "r", "y", "z", "a", "f", "p", "n", "µ", "m", "", "k", "M", "G", "T", "P", "E", "Z",
        "Y", "R", "Q",
    ];

    if rate == 0.0 {
        return "0bps".into();
    }

    // Round first so a value just below 1000 can roll over into the next prefix.
    let scientific = format!("{rate:.2e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let group = exponent.div_euclid(3);
    if !(-10..=10).contains(&group) {
        return format!("{scientific}bps");
    }
    let prefix = PREFIXES[(group + 10) as usize];
    let digits = mantissa.replace('.', "");
    let decimal = exponent.rem_euclid(3) as usize + 1;
    if decimal == digits.len() {
        format!("{digits}{prefix}bps")
    } else {
        format!("{}.{}{prefix}bps", &digits[..decimal], &digits[decimal..])
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Snapshot, format_rate};
    use crate::{config::Weathermap, prometheus::Rates, svg};

    #[test]
    fn json_exports_topology_and_the_same_rates_as_svg() {
        let map: Weathermap = toml::from_str(
            r#"
            profile = "test"
            title = "Backbone"
            [node.edge]
            instance = "edge:9100"
            icon = "router"
            x = 0
            y = 0
            [[node.edge.link]]
            name = "eth0"
            peer = "core"
            link = "10G"
            [node.core]
            icon = "l3sw"
            x = 100
            y = 0
            "#,
        )
        .unwrap();
        let traffic = [(
            ("edge:9100", "eth0"),
            Rates {
                transmit: Some(1_241_234.0),
                receive: None,
            },
        )]
        .into();
        let snapshot = Snapshot::new(&map, &traffic);
        assert_eq!(
            serde_json::to_value(&snapshot).unwrap(),
            json!({
                "title": "Backbone",
                "nodes": {
                    "edge": {"icon": "router", "label": "edge"},
                    "core": {"icon": "l3sw", "label": "core"},
                },
                "links": [{
                    "source": "edge",
                    "peer": "core",
                    "name": "eth0",
                    "speed": "10G",
                    "tx": {"label": "1.24Mbps"},
                    "rx": {"label": null},
                }],
            })
        );

        let svg = svg::render(&snapshot);
        assert!(svg.contains("<title>edge · eth0 · TX · 1.24Mbps</title>"));
        assert!(svg.contains("<title>edge · eth0 · RX · no data</title>"));
    }

    #[test]
    fn formats_si_rates_to_three_significant_digits() {
        for (rate, expected) in [
            (0.0, "0bps"),
            (0.124, "124mbps"),
            (1.0, "1.00bps"),
            (9.999, "10.0bps"),
            (99.99, "100bps"),
            (999.4, "999bps"),
            (999.5, "1.00kbps"),
            (124_000.0, "124kbps"),
            (999_500.0, "1.00Mbps"),
            (1_240_000.0, "1.24Mbps"),
            (12_400_000_000.0, "12.4Gbps"),
            (1e-100, "1.00e-100bps"),
        ] {
            assert_eq!(format_rate(rate), expected);
        }
    }
}
