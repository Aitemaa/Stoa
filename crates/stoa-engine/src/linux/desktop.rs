use std::path::Path;

pub fn with_full_path(entry: &str, programs: &[(String, &Path)]) -> String {
    let mut out = String::with_capacity(entry.len() + 64);
    for line in entry.split_inclusive('\n') {
        let replaced = line.strip_prefix("Exec=").and_then(|command| {
            let end = command.find(char::is_whitespace).unwrap_or(command.len());
            let (_, path) = programs.iter().find(|(name, _)| *name == command[..end])?;
            Some(format!("Exec={}{}", quote(path), &command[end..]))
        });
        out.push_str(replaced.as_deref().unwrap_or(line));
    }
    out
}

fn quote(path: &Path) -> String {
    let path = path.to_string_lossy();
    if path
        .chars()
        .all(|c| c.is_alphanumeric() || "/._-+@".contains(c))
    {
        return path.into_owned();
    }
    let mut out = String::from('"');
    for c in path.chars() {
        match c {
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_the_full_path() {
        let entry = "[Desktop Entry]\nName=Klio\nExec=klio %F\nIcon=klio\n\n[Desktop Action x]\nExec=klio --new\nExec=other klio\nTryExec=klio";
        let klio = Path::new("/home/me/.local/bin/klio");
        let expected = entry.replace("\nExec=klio ", "\nExec=/home/me/.local/bin/klio ");
        assert_eq!(with_full_path(entry, &[("klio".into(), klio)]), expected);
    }

    #[test]
    fn quotes_unusual_paths() {
        let klio = Path::new("/home/a $b/100%/klio");
        assert_eq!(
            with_full_path("Exec=klio\n", &[("klio".into(), klio)]),
            "Exec=\"/home/a \\\\$b/100%%/klio\"\n"
        );
    }
}
