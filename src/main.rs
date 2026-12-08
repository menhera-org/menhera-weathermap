mod config;
mod prometheus;
mod svg;
mod weathermap;

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt::Write as _,
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::{self, ExitCode},
    time::{SystemTime, UNIX_EPOCH},
};

use clap::Parser;

use crate::config::Config;

#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// TOML configuration file
    config: PathBuf,
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args.config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("menhera-weathermap: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(path: &Path) -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut config: Config =
        toml::from_str(&input).map_err(|error| format!("{}: {error}", path.display()))?;
    config
        .validate()
        .map_err(|error| format!("{}: {error}", path.display()))?;

    let mut interfaces_by_profile: BTreeMap<&str, BTreeSet<_>> = BTreeMap::new();
    let maps = config.weathermap.iter().filter(|map| map.exports_enabled());
    for map in maps.clone() {
        let interfaces = interfaces_by_profile.entry(&map.profile).or_default();
        for (name, node) in &map.node {
            for link in &node.link {
                interfaces.insert((node.instance(name), link.name.as_str()));
            }
        }
    }

    let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64();
    let mut traffic = BTreeMap::new();
    for (name, interfaces) in interfaces_by_profile {
        let rates = prometheus::fetch(&config.profile[name], &interfaces, time)
            .map_err(|error| format!("profile {name:?}: {error}"))?;
        traffic.insert(name, rates);
    }

    for map in maps {
        let snapshot = weathermap::Snapshot::new(map, &traffic[map.profile.as_str()]);
        if let Some(path) = &map.export_filename {
            let svg = svg::render(&snapshot);
            write_export(path, svg.as_bytes())
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        if let Some(path) = &map.export_json {
            let mut json = serde_json::to_vec_pretty(&snapshot)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            json.push(b'\n');
            write_export(path, &json).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(())
}

fn write_export(path: &Path, contents: &[u8]) -> io::Result<()> {
    let pid = process::id();
    for attempt in 0.. {
        let temp = path.with_file_name(format!(".weathermap-{pid}-{attempt}.tmp"));
        let mut file = match File::create_new(&temp) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let written = file.write_all(contents);
        drop(file);
        let result = written.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        return result;
    }
    unreachable!()
}

fn percent_encode(bytes: &[u8]) -> String {
    let mut encoded = String::new();
    for &byte in bytes {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => write!(encoded, "%{byte:02X}").unwrap(),
        }
    }
    encoded
}
