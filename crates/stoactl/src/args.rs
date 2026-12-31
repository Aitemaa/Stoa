#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    List {
        json: bool,
    },
    Check,
    Install {
        app: String,
        choices: Option<String>,
    },
    Update {
        app: Option<String>,
    },
    Open {
        app: String,
    },
    Uninstall {
        app: String,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Consent {
    pub yes: bool,
    pub close_running: bool,
}

pub fn parse(args: &[String]) -> Result<(Command, Consent), String> {
    let mut consent = Consent::default();
    let mut json = false;
    let mut all = false;
    let mut choices = None;
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok((Command::Help, consent)),
            "--version" | "-V" => return Ok((Command::Version, consent)),
            "--yes" | "-y" => consent.yes = true,
            "--close-running" => consent.close_running = true,
            "--json" => json = true,
            "--all" => all = true,
            "--choices" => match args.next() {
                Some(list) if !list.starts_with('-') => choices = Some(list.clone()),
                _ => return Err("--choices needs a list such as a,b or none".into()),
            },
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            word => words.push(word),
        }
    }
    let command = match words[..] {
        [] => return Err("no command given".into()),
        ["list"] => Command::List { json },
        ["check"] => Command::Check,
        ["install", app] => Command::Install {
            app: app.into(),
            choices: choices.clone(),
        },
        ["update"] => Command::Update { app: None },
        ["update", _] if all => return Err("give an app or --all, not both".into()),
        ["update", app] => Command::Update {
            app: Some(app.into()),
        },
        ["open", app] => Command::Open { app: app.into() },
        ["uninstall", app] => Command::Uninstall { app: app.into() },
        ["install" | "open" | "uninstall"] => {
            return Err(format!("{} needs the name of an app", words[0]));
        }
        [
            "list" | "check" | "install" | "update" | "open" | "uninstall",
            ..,
        ] => {
            return Err(format!("too many names after {}", words[0]));
        }
        _ => return Err(format!("unknown command {}", words[0])),
    };
    let changes = matches!(
        command,
        Command::Install { .. } | Command::Update { .. } | Command::Uninstall { .. }
    );
    if choices.is_some() && !matches!(command, Command::Install { .. }) {
        return Err("--choices only works with install".into());
    }
    if json && !matches!(command, Command::List { .. }) {
        return Err("--json only works with list".into());
    }
    if all && !matches!(command, Command::Update { .. }) {
        return Err("--all only works with update".into());
    }
    if consent != Consent::default() && !changes {
        return Err(
            "--yes and --close-running only work with install, update and uninstall".into(),
        );
    }
    Ok((command, consent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(line: &str) -> Result<(Command, Consent), String> {
        let args: Vec<String> = line.split_whitespace().map(String::from).collect();
        parse(&args)
    }

    #[test]
    fn commands() {
        let none = Consent::default();
        assert_eq!(run("list --json"), Ok((Command::List { json: true }, none)));
        assert_eq!(run("update"), Ok((Command::Update { app: None }, none)));
        assert_eq!(run("update --all"), run("update"));
        let consent = Consent {
            yes: true,
            close_running: true,
        };
        let install = |choices: Option<&str>| Command::Install {
            app: "klio".into(),
            choices: choices.map(String::from),
        };
        assert_eq!(
            run("install klio --yes --close-running"),
            Ok((install(None), consent))
        );
        assert_eq!(
            run("install klio --choices startup,openwith"),
            Ok((install(Some("startup,openwith")), none))
        );
        assert_eq!(run("--version"), Ok((Command::Version, none)));
    }

    #[test]
    fn wrong_usage() {
        for line in [
            "",
            "launch",
            "install",
            "install a b",
            "update --all klio",
            "list --all",
            "check --yes",
            "open klio --json",
            "list --what",
            "install klio --choices",
            "install klio --choices --yes",
            "update klio --choices none",
        ] {
            assert!(run(line).is_err(), "{line}");
        }
    }
}
