use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

use crate::{
    config::{Icon, LabelPosition},
    percent_encode,
    weathermap::Snapshot,
};

const FONT_SIZE: f64 = 12.0;
const RATE_FONT_SIZE: f64 = 11.0;
const RATE_LABEL_GAP: f64 = 2.0;
const TITLE_SIZE: f64 = 20.0;
const PADDING: f64 = 16.0;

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

pub fn render(map: &Snapshot<'_>) -> String {
    let mut body = String::new();
    let mut bounds = Bounds::new();
    if map.nodes.is_empty() {
        bounds.include(0.0, 0.0);
    }
    let icons: BTreeSet<_> = map.nodes.values().map(|node| node.icon).collect();
    body.push_str("<defs>\n");
    for icon in icons {
        let (id, width, height, bytes) = icon.asset();
        let data = percent_encode(bytes);
        writeln!(body, r#"<symbol id="icon-{id}" viewBox="0 0 {width} {height}"><image width="{width}" height="{height}" xlink:href="data:image/svg+xml,{data}"/></symbol>"#).unwrap();
    }
    body.push_str("</defs>\n");

    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for link in &map.links {
        let endpoints = (link.source.min(link.peer), link.source.max(link.peer));
        groups.entry(endpoints).or_default().push(link);
    }
    for ((first, second), links) in groups {
        let (first, second) = (&map.nodes[first], &map.nodes[second]);
        let dx = second.x - first.x;
        let dy = second.y - first.y;
        let distance = dx.hypot(dy);
        let normal = (-dy / distance, dx / distance);
        // Parallel links fan out from the nodes, with a separate meeting point for each pair.
        let spacing = 2.0 * (RATE_FONT_SIZE + RATE_LABEL_GAP);
        let mut offset = -spacing * (links.len() - 1) as f64 / 2.0;
        for link in links {
            let name = link.source;
            let source = &map.nodes[name];
            let peer = &map.nodes[link.peer];
            let middle_x = source.x.midpoint(peer.x) + offset * normal.0;
            let middle_y = source.y.midpoint(peer.y) + offset * normal.1;
            let width = link.stroke_width;
            for (label, from, rate) in [("TX", source, &link.tx), ("RX", peer, &link.rx)] {
                let dx = middle_x - from.x;
                let dy = middle_y - from.y;
                let length = dx.hypot(dy);
                let angle = dy.atan2(dx);
                let degrees = angle.to_degrees();
                let tail = -length;
                let head = -(width * 2.0).min(length / 2.0);
                let wing = -width;
                let value = rate.label.as_deref();
                let dash = if value.is_none() {
                    r#" stroke-dasharray="4 3""#
                } else {
                    ""
                };
                let color = escape(rate.color);
                let description = escape(&format!(
                    "{name} · {} · {label} · {}",
                    link.name,
                    value.unwrap_or("no data"),
                ));
                // Local x follows the flow, ending at the shared arrow tip at (0, 0).
                writeln!(body, r#"<g transform="translate({middle_x} {middle_y}) rotate({degrees})"><title>{description}</title><path d="M {tail} 0 H {head}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round"{dash}/><path d="M 0 0 L {head} {wing} V {width} Z" fill="{color}"/>"#).unwrap();
                if let Some(value) = value {
                    let (_, icon_width, icon_height, _) = from.icon.asset();
                    let half_width = from.size / 2.0;
                    let half_height = half_width * (icon_height / icon_width);
                    let icon_edge =
                        (half_width / angle.cos().abs()).min(half_height / angle.sin().abs());
                    let start = (tail + icon_edge).min(head);
                    let space = (head - start - 2.0 * RATE_LABEL_GAP).max(0.0);
                    let x = start.midpoint(head);
                    let font_size =
                        RATE_FONT_SIZE.min(space / (0.65 * value.chars().count() as f64));
                    let halo = 2.0 * font_size / RATE_FONT_SIZE;
                    // Prefer left to right, with top to bottom for vertical arrows.
                    let rotation = if dx < 0.0 || (dx == 0.0 && dy < 0.0) {
                        180
                    } else {
                        0
                    };
                    writeln!(body, r#"<text x="{x}" y="0" transform="rotate({rotation} {x} 0)" text-anchor="middle" dominant-baseline="central" font-size="{font_size}" stroke="white" stroke-width="{halo}" stroke-linejoin="round" paint-order="stroke">{value}</text>"#).unwrap();
                }
                body.push_str("</g>\n");
                let margin = width.max(RATE_FONT_SIZE / 2.0 + 1.0);
                bounds.include(from.x.min(middle_x) - margin, from.y.min(middle_y) - margin);
                bounds.include(from.x.max(middle_x) + margin, from.y.max(middle_y) + margin);
            }
            offset += spacing;
        }
    }

    for node in map.nodes.values() {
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

        let label = node.label;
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
        (bounds.max_x - bounds.min_x).max(text_width(map.title, TITLE_SIZE)) + PADDING * 2.0;
    let height = bounds.max_y - y + PADDING;
    let title_x = x + PADDING;
    let title_y = y + PADDING + TITLE_SIZE;
    let title = escape(map.title);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="{x} {y} {width} {height}" font-family="sans-serif" font-size="{FONT_SIZE}" fill="#202124" role="img" aria-labelledby="map-title">
<title id="map-title">{title}</title>
<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="white"/>
<text x="{title_x}" y="{title_y}" font-size="{TITLE_SIZE}" font-weight="bold">{title}</text>
{body}</svg>
"##
    )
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
