use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub profile: BTreeMap<String, Profile>,
    pub weathermap: Vec<Weathermap>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Profile {
    pub prometheus_endpoint: String,
    pub transmit_counter_name: String,
    pub receive_counter_name: String,
    pub bit_factor: f64,
    pub job: Option<String>,
    pub device_label_name: String,
    #[serde(default = "default_instance_label_name")]
    pub instance_label_name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Weathermap {
    pub profile: String,
    pub title: String,
    pub export_filename: Option<PathBuf>,
    pub export_json: Option<PathBuf>,
    #[serde(default)]
    pub color_scale: Vec<ColorStep>,
    pub node: BTreeMap<String, Node>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorStep {
    pub min: f64,
    pub color: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Node {
    pub instance: Option<String>,
    pub icon: Icon,
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_size")]
    pub size: f64,
    pub label: Option<String>,
    #[serde(default)]
    pub label_position: LabelPosition,
    #[serde(default)]
    pub link: Vec<Link>,
}

fn default_size() -> f64 {
    32.0
}

fn default_instance_label_name() -> String {
    "instance".into()
}

impl Node {
    pub fn instance<'a>(&'a self, name: &'a str) -> &'a str {
        self.instance.as_deref().unwrap_or(name)
    }
}

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Icon {
    L2sw,
    L3sw,
    Router,
    L2cloud,
    L3cloud,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelPosition {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub name: String,
    pub peer: String,
    pub link: LinkSpeed,
}

#[derive(Deserialize, Serialize)]
pub enum LinkSpeed {
    #[serde(rename = "1G")]
    G1,
    #[serde(rename = "10G")]
    G10,
    #[serde(rename = "25G")]
    G25,
    #[serde(rename = "40G")]
    G40,
    #[serde(rename = "100G")]
    G100,
    #[serde(rename = "400G")]
    G400,
    #[serde(rename = "800G")]
    G800,
}

impl LinkSpeed {
    pub fn stroke_width(&self) -> f64 {
        match self {
            Self::G1 => 2.0,
            Self::G10 => 3.0,
            Self::G25 => 4.0,
            Self::G40 => 5.0,
            Self::G100 => 6.0,
            Self::G400 => 7.0,
            Self::G800 => 8.0,
        }
    }
}

impl Config {
    pub fn validate(&mut self) -> Result<(), String> {
        for (name, profile) in &self.profile {
            profile
                .validate()
                .map_err(|error| format!("profile {name:?}: {error}"))?;
        }

        for map in &mut self.weathermap {
            map.validate()
                .map_err(|error| format!("map {:?}: {error}", map.title))?;
            if !self.profile.contains_key(&map.profile) {
                return Err(format!(
                    "map {:?} references unknown profile {:?}",
                    map.title, map.profile
                ));
            }
        }
        Ok(())
    }
}

impl Profile {
    fn validate(&self) -> Result<(), &'static str> {
        if !self.bit_factor.is_finite() || self.bit_factor <= 0.0 {
            return Err("bit-factor must be positive and finite");
        }
        for name in [&self.instance_label_name, &self.device_label_name] {
            let mut bytes = name.bytes();
            let valid_start = bytes
                .next()
                .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic());
            if !valid_start
                || !bytes.all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
                || name == "__name__"
            {
                return Err(
                    "instance-label-name and device-label-name must be valid Prometheus label names other than __name__",
                );
            }
            if self.job.is_some() && name == "job" {
                return Err(
                    "instance-label-name and device-label-name cannot be job when a job filter is set",
                );
            }
        }
        if self.instance_label_name == self.device_label_name {
            return Err("instance-label-name and device-label-name must differ");
        }
        Ok(())
    }
}

impl Weathermap {
    pub fn exports_enabled(&self) -> bool {
        self.export_filename.is_some() || self.export_json.is_some()
    }

    fn validate(&mut self) -> Result<(), String> {
        if self.export_filename.is_some() && self.export_filename == self.export_json {
            return Err("export-filename and export-json need different paths".into());
        }
        for step in &self.color_scale {
            if !step.min.is_finite() || step.min < 0.0 || step.color.trim().is_empty() {
                return Err(
                    "each color-scale entry needs a nonnegative, finite min and a color".into(),
                );
            }
        }
        self.color_scale
            .sort_by(|left, right| left.min.total_cmp(&right.min));
        for (name, node) in &self.node {
            if !node.x.is_finite()
                || !node.y.is_finite()
                || !node.size.is_finite()
                || node.size <= 0.0
            {
                return Err(format!(
                    "node {name:?} needs finite coordinates and a positive, finite size"
                ));
            }
            for link in &node.link {
                let Some(peer) = self.node.get(&link.peer) else {
                    return Err(format!(
                        "link {:?} on node {name:?} references unknown peer {:?}",
                        link.name, link.peer
                    ));
                };
                if node.x == peer.x && node.y == peer.y {
                    return Err(format!(
                        "link {:?} on node {name:?} needs endpoints at different coordinates",
                        link.name
                    ));
                }
            }
        }
        Ok(())
    }
}
