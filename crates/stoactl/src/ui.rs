use std::{
    io::{self, BufRead, IsTerminal, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use stoa_core::AppState;
use stoa_engine::{
    Engine, Installation, OldApp, Step,
    catalog::{App, Task},
};

pub fn version(found: &Installation) -> String {
    match found.installed.map(|i| i.version) {
        Some(Some(version)) => version.to_string(),
        Some(None) => "unknown".into(),
        None => "-".into(),
    }
}

pub fn table(rows: &[(&App, Installation)]) {
    println!(
        "{:<7}{:<16}{:<11}{:<9}Status",
        "App", "Name", "Installed", "Latest"
    );
    for (app, found) in rows {
        let mut status = found.state.label().to_string();
        if let (AppState::InstalledElsewhere, Some(path)) = (found.state, &found.path) {
            status = format!("{status}, at {}", path.display());
        }
        println!(
            "{:<7}{:<16}{:<11}{:<9}{status}",
            app.id,
            app.name,
            version(found),
            app.version
        );
    }
}

pub fn choices(app: &App, offered: &[Task]) {
    if offered.is_empty() {
        return;
    }
    println!("The {} installer will also:", app.name);
    for task in offered {
        let picked = if task.default { "yes" } else { "no" };
        println!("  {:<13}{picked:<5}{}", task.id, task.label);
    }
    println!("Change this with --choices <a,b> or --choices none.");
}

pub fn json(rows: &[(&App, Installation)], old: &[OldApp]) -> String {
    let apps: Vec<_> = rows
        .iter()
        .map(|(app, found)| {
            serde_json::json!({
                "id": app.id,
                "name": app.name,
                "installed": found.installed.and_then(|i| i.version).map(|v| v.to_string()),
                "latest": app.version,
                "state": found.state.id(),
                "path": found.path,
            })
        })
        .collect();
    let old: Vec<_> = old
        .iter()
        .map(|o| serde_json::json!({ "id": o.id, "replaced_by": o.new_id }))
        .collect();
    format!("{:#}", serde_json::json!({ "apps": apps, "old": old }))
}

pub fn paths(title: &str, paths: &[PathBuf]) {
    if !paths.is_empty() {
        println!("{title}");
        for path in paths {
            println!("  {}", path.display());
        }
    }
}

pub fn last_check(engine: &Engine) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    engine
        .last_check()
        .map_or("never".into(), |then| ago(now.saturating_sub(then)))
}

fn ago(seconds: u64) -> String {
    let (n, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3600 => (seconds / 60, "minute"),
        3600..86400 => (seconds / 3600, "hour"),
        _ => (seconds / 86400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

pub fn ask(question: &str) -> Option<bool> {
    if !io::stdin().is_terminal() {
        return None;
    }
    print!("{question} [y/N] ");
    io::stdout().flush().ok()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer).ok()?;
    Some(matches!(answer.trim(), "y" | "Y" | "yes"))
}

pub struct Progress {
    name: String,
    shown: String,
    visible: bool,
}

impl Progress {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            shown: String::new(),
            visible: io::stderr().is_terminal(),
        }
    }

    pub fn show(&mut self, step: Step) {
        let text = match step {
            Step::Downloading { done, total } => {
                format!("Downloading {} {}%", self.name, done * 100 / total.max(1))
            }
            Step::Closing => format!("Closing {}", self.name),
            Step::Installing => format!("Installing {}", self.name),
        };
        if self.visible && text != self.shown {
            self.clear();
            eprint!("{text}");
            self.shown = text;
        }
    }

    pub fn clear(&mut self) {
        if !self.shown.is_empty() {
            eprint!("\r{}\r", " ".repeat(self.shown.chars().count()));
            self.shown.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn times() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(61), "1 minute ago");
        assert_eq!(ago(7300), "2 hours ago");
        assert_eq!(ago(200_000), "2 days ago");
    }
}
