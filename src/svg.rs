use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

use crate::{
    config::{Icon, LabelPosition, Weathermap},
    percent_encode,
    prometheus::Traffic,
};

const FONT_SIZE: f64 = 12.0;
const RATE_FONT_SIZE: f64 = 11.0;
const RATE_LABEL_GAP: f64 = 3.0;
const TITLE_SIZE: f64 = 20.0;
const PADDING: f64 = 16.0;
const DEFAULT_COLOR: &str = "#aaa";
const UNKNOWN_COLOR: &str = "#737373";

impl Icon {
    fn asset(self) -> (&'static str, f64, f64, &'static [u8]) {
        match self {
            Self::L2sw => ("l2sw", 75.568, 56.146, include_bytes!("../icons/l2sw.svg")),
            Self::L3sw => ("l3sw", 75.816, 56.33, include_bytes!("../icons/l3sw.svg")),
            Self::Router => (
                "router",
                74.483,
                61.327,
                include_bytes!("../icons/router.svg"),
            ),
            Self::L2cloud => (
                "l2cloud",
                70.989,
                42.36,
                include_bytes!("../icons/l2cloud.svg"),
            ),
            Self::L3cloud => (
                "l3cloud",
                69.951,
                41.741,
                include_bytes!("../icons/l3cloud.svg"),
            ),
        }
    }
}

struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    fn new() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        }
    }

    fn include(&mut self, x: f64, y: f64) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
    }
}

pub fn render(map: &Weathermap, traffic: &Traffic<'_>) -> String {
    let mut body = String::new();
    let mut bounds = Bounds::new();
    if map.node.is_empty() {
        bounds.include(0.0, 0.0);
    }
    let icons: BTreeSet<_> = map.node.values().map(|node| node.icon).collect();
    body.push_str("<defs>\n");
    for icon in icons {
        let (id, width, height, bytes) = icon.asset();
        let data = percent_encode(bytes);
        writeln!(body, r#"<symbol id="icon-{id}" viewBox="0 0 {width} {height}"><image width="{width}" height="{height}" xlink:href="data:image/svg+xml,{data}"/></symbol>"#).unwrap();
    }
    body.push_str("</defs>\n");

    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (name, node) in &map.node {
        for link in &node.link {
            let endpoints = (name.min(&link.peer), name.max(&link.peer));
            groups.entry(endpoints).or_default().push((name, link));
        }
    }
    for ((first, second), links) in groups {
        let (first, second) = (&map.node[first], &map.node[second]);
        let dx = second.x - first.x;
        let dy = second.y - first.y;
        let distance = dx.hypot(dy);
        let normal = (-dy / distance, dx / distance);
        let label_span = |value: &str| {
            normal.0.abs() * text_width(value, RATE_FONT_SIZE) + normal.1.abs() * RATE_FONT_SIZE
        };
        let links: Vec<_> = links
            .into_iter()
            .map(|(name, link)| {
                let source = &map.node[name];
                let rates = traffic
                    .get(&(source.instance(name), link.name.as_str()))
                    .copied()
                    .unwrap_or_default();
                let labels = [
                    rates.transmit.map(format_rate),
                    rates.receive.map(format_rate),
                ];
                (name, link, rates, labels)
            })
            .collect();
        let link_gap = 2.0
            * links
                .iter()
                .flat_map(|(_, _, _, labels)| labels.iter().flatten())
                .map(|label| label_span(label) + 2.0 * RATE_LABEL_GAP)
                .fold(0.0, f64::max);
        let group_width: f64 = links
            .iter()
            .map(|(_, link, _, _)| 4.0 * link.link.stroke_width() + 4.0)
            .sum::<f64>()
            + link_gap * (links.len() - 1) as f64;
        let mut offset = -group_width / 2.0;
        for (name, link, rates, [transmit, receive]) in links {
            let source = &map.node[name];
            let destination = &map.node[&link.peer];
            let width = link.link.stroke_width();
            offset += width + 1.0;
            for (label, from, to, rate, value, side) in [
                ("TX", source, destination, rates.transmit, transmit, -1.0),
                ("RX", destination, source, rates.receive, receive, 1.0),
            ] {
                let (x1, y1, x2, y2) = (from.x, from.y, to.x, to.y);
                let lane_x = offset * normal.0;
                let lane_y = offset * normal.1;
                let (color, dash) = match rate {
                    Some(rate) => (known_color(map, rate), ""),
                    None => (UNKNOWN_COLOR, r#" stroke-dasharray="4 3""#),
                };
                let color = escape(color);
                let description = escape(&format!(
                    "{name} · {} · {label} · {}",
                    link.name,
                    value.as_deref().unwrap_or("no data"),
                ));
                let middle_x = x1.midpoint(x2) + lane_x;
                let middle_y = y1.midpoint(y2) + lane_y;
                // The curves meet at the icons and reach their full spacing at the midpoint.
                let control_x = (x2 - x1) / 3.0;
                let control_y = (y2 - y1) / 3.0;
                let bow_x = lane_x * (4.0 / 3.0);
                let bow_y = lane_y * (4.0 / 3.0);
                let ax = x1 + control_x + bow_x;
                let ay = y1 + control_y + bow_y;
                let bx = x2 - control_x + bow_x;
                let by = y2 - control_y + bow_y;
                let direction_x = (to.x - from.x) / distance;
                let direction_y = (to.y - from.y) / distance;
                let length = (width * 2.0).min(distance / 2.0);
                let tip_x = middle_x + length / 2.0 * direction_x;
                let tip_y = middle_y + length / 2.0 * direction_y;
                let base_x = middle_x - length / 2.0 * direction_x;
                let base_y = middle_y - length / 2.0 * direction_y;
                let wing_x = normal.0 * width;
                let wing_y = normal.1 * width;
                writeln!(body, r#"<g><title>{description}</title><path d="M {x1} {y1} C {ax} {ay} {bx} {by} {x2} {y2}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round"{dash}/><path d="M {tip_x} {tip_y} L {} {} L {} {} Z" fill="{color}"/>"#,
                    base_x + wing_x, base_y + wing_y, base_x - wing_x, base_y - wing_y).unwrap();
                if let Some(value) = value {
                    let shift = side * (width + 1.0 + RATE_LABEL_GAP + label_span(&value) / 2.0);
                    let x = middle_x + shift * normal.0;
                    let y = middle_y + shift * normal.1;
                    let half_width = text_width(&value, RATE_FONT_SIZE) / 2.0 + 1.0;
                    let half_height = RATE_FONT_SIZE / 2.0 + 1.0;
                    bounds.include(x - half_width, y - half_height);
                    bounds.include(x + half_width, y + half_height);
                    writeln!(body, r#"<text x="{x}" y="{y}" text-anchor="middle" dominant-baseline="central" font-size="{RATE_FONT_SIZE}" stroke="white" stroke-width="2" stroke-linejoin="round" paint-order="stroke">{value}</text>"#).unwrap();
                }
                body.push_str("</g>\n");
                bounds.include(
                    x1.min(x2) + lane_x.min(0.0) - width,
                    y1.min(y2) + lane_y.min(0.0) - width,
                );
                bounds.include(
                    x1.max(x2) + lane_x.max(0.0) + width,
                    y1.max(y2) + lane_y.max(0.0) + width,
                );
                offset += 2.0 * width + 2.0;
            }
            offset += link_gap - (width + 1.0);
        }
    }

    for (name, node) in &map.node {
        let (id, width, height, _) = node.icon.asset();
        let height = node.size * (height / width);
        let left = node.x - node.size / 2.0;
        let right = node.x + node.size / 2.0;
        let top = node.y - height / 2.0;
        let bottom = node.y + height / 2.0;
        bounds.include(left, top);
        bounds.include(right, bottom);
        writeln!(
            body,
            r##"<use x="{left}" y="{top}" width="{}" height="{height}" xlink:href="#icon-{id}"/>"##,
            node.size
        )
        .unwrap();

        let label = node.label.as_deref().unwrap_or(name);
        let (x, y, anchor) = match node.label_position {
            LabelPosition::Top => (node.x, top - 4.0, "middle"),
            LabelPosition::Bottom => (node.x, bottom + FONT_SIZE, "middle"),
            LabelPosition::Left => (left - 4.0, node.y + FONT_SIZE / 3.0, "end"),
            LabelPosition::Right => (right + 4.0, node.y + FONT_SIZE / 3.0, "start"),
        };
        let text_width = text_width(label, FONT_SIZE);
        let text_left = match node.label_position {
            LabelPosition::Top | LabelPosition::Bottom => x - text_width / 2.0,
            LabelPosition::Left => x - text_width,
            LabelPosition::Right => x,
        };
        bounds.include(text_left, y - FONT_SIZE);
        bounds.include(text_left + text_width, y + FONT_SIZE / 3.0);
        writeln!(
            body,
            r#"<text x="{x}" y="{y}" text-anchor="{anchor}">{}</text>"#,
            escape(label)
        )
        .unwrap();
    }

    let x = bounds.min_x - PADDING;
    let y = bounds.min_y - PADDING * 2.0 - TITLE_SIZE;
    let width =
        (bounds.max_x - bounds.min_x).max(text_width(&map.title, TITLE_SIZE)) + PADDING * 2.0;
    let height = bounds.max_y - y + PADDING;
    let title_x = x + PADDING;
    let title_y = y + PADDING + TITLE_SIZE;
    let title = escape(&map.title);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="{x} {y} {width} {height}" font-family="sans-serif" font-size="{FONT_SIZE}" fill="#202124" role="img" aria-labelledby="map-title">
<title id="map-title">{title}</title>
<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="white"/>
<text x="{title_x}" y="{title_y}" font-size="{TITLE_SIZE}" font-weight="bold">{title}</text>
{body}</svg>
"##
    )
}

fn known_color(map: &Weathermap, rate: f64) -> &str {
    map.color_scale
        .iter()
        .rev()
        .find(|step| rate >= step.min)
        .map_or(DEFAULT_COLOR, |step| step.color.as_str())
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

fn text_width(text: &str, font_size: f64) -> f64 {
    text.chars()
        .map(|ch| if ch.is_ascii() { 0.8 } else { 1.1 })
        .sum::<f64>()
        * font_size
}

fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'.. => {
                escaped.push(ch)
            }
            _ => escaped.push('\u{fffd}'),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::format_rate;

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
