const MAX_CHARS: usize = 2000;
const SKIPPED_SECTIONS: [&str; 2] = ["new contributors", "download"];

pub fn to_plain_text(markdown: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in markdown.lines().map(str::trim) {
        if let Some(title) = heading(line) {
            skipping = SKIPPED_SECTIONS.contains(&title.to_lowercase().as_str());
        }
        if heading(line).is_some_and(|t| t.eq_ignore_ascii_case("what's changed")) {
            continue;
        }
        if line.starts_with("**Full Changelog**") {
            skipping = false;
            continue;
        }
        if skipping {
            continue;
        }
        let text = heading(line).unwrap_or(line);
        let text = text
            .strip_prefix("* ")
            .map_or(text.to_string(), |t| format!("- {t}"));
        let text = drop_commit_style(&drop_credit(&unlink(&text)))
            .replace(['`'], "")
            .replace("**", "");
        if !(text.is_empty() && lines.last().is_none_or(String::is_empty)) {
            lines.push(text);
        }
    }
    let text = lines.join("\n");
    let text = text.trim();
    match text.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_string(),
    }
}

fn heading(line: &str) -> Option<&str> {
    let text = line.trim_start_matches('#');
    (text.len() < line.len() && text.starts_with(' ')).then(|| text.trim())
}

fn drop_credit(line: &str) -> String {
    match line.rfind(" by @") {
        Some(at) if line[at..].contains(" in https://github.com/") => line[..at].to_string(),
        _ => line.to_string(),
    }
}

fn drop_commit_style(line: &str) -> String {
    const KINDS: [&str; 7] = ["feat", "fix", "perf", "docs", "chore", "refactor", "build"];
    let Some((kind, text)) = line.strip_prefix("- ").and_then(|l| l.split_once(": ")) else {
        return line.to_string();
    };
    let kind = kind.split('(').next().unwrap_or(kind);
    if !KINDS.contains(&kind.trim_end_matches('!')) {
        return line.to_string();
    }
    let text = match text.rsplit_once(" (v") {
        Some((text, version)) if version.ends_with(')') => text,
        _ => text,
    };
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    format!("- {}{}", first.unwrap_or_default(), letters.as_str())
}

fn unlink(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let Some((label, after)) = rest[open + 1..].split_once("](") else {
            break;
        };
        let Some((_, tail)) = after.split_once(')') else {
            break;
        };
        match rest[..open].strip_suffix('!') {
            Some(before) => out.push_str(before),
            None => {
                out.push_str(&rest[..open]);
                out.push_str(label);
            }
        }
        rest = tail;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_generated_notes() {
        let notes = "## What's Changed\r\n* fix: quit on Windows (v0.3.1) by @Aitemaa in https://github.com/Aitemaa/Golem/pull/2\r\n\r\n## New Contributors\r\n* @Aitemaa made their first contribution\r\n\r\n**Full Changelog**: https://github.com/x";
        assert_eq!(to_plain_text(notes), "- Quit on Windows");
    }

    #[test]
    fn cleans_written_notes() {
        let notes = "Intro.\n\n## Fixed\n- Failed with a `GLIBC_2.43` **error**.\n\n\n## Download\n- **Windows:** x\n\nSee the [notes](https://a.b/c) here.";
        assert_eq!(
            to_plain_text(notes),
            "Intro.\n\nFixed\n- Failed with a GLIBC_2.43 error."
        );
        assert_eq!(
            to_plain_text("See the [notes](https://a.b/c) here [now]."),
            "See the notes here [now]."
        );
    }

    #[test]
    fn pictures_are_left_out() {
        let notes = "Intro.\n\n![The window](https://a.b/c.png)\n\n- New! [Notes](https://a.b/c)";
        assert_eq!(to_plain_text(notes), "Intro.\n\n- New! Notes");
    }

    #[test]
    fn only_commit_prefixes_are_dropped() {
        let notes = "- feat(ui)!: add a menu\n- Note: this stays (v2)";
        assert_eq!(
            to_plain_text(notes),
            "- Add a menu\n- Note: this stays (v2)"
        );
    }

    #[test]
    fn long_notes_are_cut_on_a_character() {
        let text = to_plain_text(&"é".repeat(MAX_CHARS + 5));
        assert_eq!(text.chars().count(), MAX_CHARS + 1);
    }
}
