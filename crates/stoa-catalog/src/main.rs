mod build;
mod notes;
mod sign;

use std::{env, error::Error, fs, path::Path, process::ExitCode};

use stoa_engine::catalog::{self, Catalog};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "\
usage:
  stoa-catalog build <suite.json> <releases-dir> <serial> <generated> <out.json>
  stoa-catalog changes <new.json> [<live catalog>]
  stoa-catalog sign <in.json> <out> [<live catalog>]
  stoa-catalog verify <catalog>
  stoa-catalog keygen <name> <dir>

sign reads STOA_SIGNING_KEY and STOA_SIGNING_PASSWORD. keygen reads STOA_SIGNING_PASSWORD.
changes exits with 2 when there is nothing new.";

const USAGE_ERROR: u8 = 64;
const NOTHING_NEW: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["build", suite, releases, serial, generated, out] => {
            build(suite, releases, serial, generated, out)
        }
        ["changes", new] => changes(new, None),
        ["changes", new, live] => changes(new, Some(live)),
        ["sign", input, out] => sign(input, out, None),
        ["sign", input, out, live] => sign(input, out, Some(live)),
        ["verify", file] => verify(file),
        ["keygen", name, dir] => sign::keygen(name, Path::new(dir)).map(|()| ExitCode::SUCCESS),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    result.unwrap_or_else(|e| {
        eprintln!("error: {e}");
        ExitCode::FAILURE
    })
}

fn build(
    suite: &str,
    releases: &str,
    serial: &str,
    generated: &str,
    out: &str,
) -> Result<ExitCode> {
    let suite = serde_json::from_slice(&fs::read(suite)?)?;
    let built = build::build(suite, Path::new(releases), serial.parse()?, generated)?;
    let mut json = serde_json::to_vec_pretty(&built)?;
    json.push(b'\n');
    catalog::parse(&json)?;
    fs::write(out, json)?;
    println!("{out}: {} apps, serial {}", built.apps.len(), built.serial);
    Ok(ExitCode::SUCCESS)
}

fn changes(new: &str, live: Option<&str>) -> Result<ExitCode> {
    let new = catalog::parse(&fs::read(new)?)?;
    let live = read_live(live)?;
    let lines = describe_changes(&new, live.as_ref());
    if lines.is_empty() {
        println!("Nothing new.");
        return Ok(ExitCode::from(NOTHING_NEW));
    }
    println!("{}", lines.join("\n"));
    Ok(ExitCode::SUCCESS)
}

fn describe_changes(new: &Catalog, live: Option<&Catalog>) -> Vec<String> {
    let old = live.map_or(&[][..], |c| &c.apps);
    let mut lines = Vec::new();
    for app in &new.apps {
        match old.iter().find(|o| o.id == app.id) {
            None => lines.push(format!("- **{}** {} (new)", app.name, app.version)),
            Some(o) if o.version != app.version => lines.push(format!(
                "- **{}** {} → {}",
                app.name, o.version, app.version
            )),
            Some(o) if o != app => {
                lines.push(format!("- **{}** {} (details)", app.name, app.version));
            }
            Some(_) => {}
        }
    }
    for gone in old.iter().filter(|o| new.apps.iter().all(|a| a.id != o.id)) {
        lines.push(format!("- **{}** (removed)", gone.name));
    }
    lines
}

fn sign(input: &str, out: &str, live: Option<&str>) -> Result<ExitCode> {
    let json = fs::read(input)?;
    let serial = catalog::parse(&json)?.serial;
    if let Some(live) = read_live(live)?
        && live.serial >= serial
    {
        return Err(format!(
            "serial {serial} is not newer than the live one, {}",
            live.serial
        )
        .into());
    }
    let signed = sign::sign(
        &json,
        serial,
        &env::var("STOA_SIGNING_KEY")?,
        env::var("STOA_SIGNING_PASSWORD")?.trim(),
    )?;
    catalog::open(&signed)?;
    fs::write(out, signed)?;
    println!("{out}: signed, serial {serial}");
    Ok(ExitCode::SUCCESS)
}

fn verify(file: &str) -> Result<ExitCode> {
    let catalog = catalog::open(&fs::read(file)?)?;
    println!(
        "Valid. Serial {}, made {}",
        catalog.serial, catalog.generated
    );
    for app in &catalog.apps {
        println!("  {:<14} {}", app.name, app.version);
    }
    Ok(ExitCode::SUCCESS)
}

fn read_live(path: Option<&str>) -> Result<Option<Catalog>> {
    path.map(|p| Ok(catalog::open(&fs::read(p)?)?)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(version: &str, notes: &str) -> Catalog {
        serde_json::from_value(serde_json::json!({
            "schema": 1, "serial": 1, "generated": "now",
            "apps": [{
                "id": "klio", "name": "Klio Pad", "letter": 0, "summary": "", "replaces": "", "license": "MIT",
                "repo": "https://github.com/Aitemaa/Klio", "version": version, "released": "", "notes": notes,
                "version_probe": true
            }]
        }))
        .unwrap()
    }

    #[test]
    fn describes_what_changed() {
        let old = catalog("0.1.4", "");
        assert_eq!(
            describe_changes(&catalog("0.1.5", ""), Some(&old)),
            ["- **Klio Pad** 0.1.4 → 0.1.5"]
        );
        assert_eq!(
            describe_changes(&catalog("0.1.4", "x"), Some(&old)),
            ["- **Klio Pad** 0.1.4 (details)"]
        );
        assert_eq!(describe_changes(&old, None), ["- **Klio Pad** 0.1.4 (new)"]);
        let mut same = old.clone();
        same.serial = 2;
        assert!(describe_changes(&same, Some(&old)).is_empty());
        same.apps.clear();
        assert_eq!(
            describe_changes(&same, Some(&old)),
            ["- **Klio Pad** (removed)"]
        );
    }
}
