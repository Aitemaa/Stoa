use std::{fs, path::PathBuf};

use crate::Paths;

const RENAMED: [(&str, &str); 6] = [
    ("kadex", "klio"),
    ("kapix", "argus"),
    ("karec", "rhea"),
    ("kalab", "enki"),
    ("kavox", "lyra"),
    ("kalux", "iris"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldApp {
    pub id: &'static str,
    pub new_id: &'static str,
    pub files: Vec<PathBuf>,
    pub data: Vec<PathBuf>,
}

pub fn find(paths: &Paths) -> Vec<OldApp> {
    RENAMED
        .iter()
        .filter(|(id, _)| paths.bin.join(id).is_file())
        .map(|&(id, new_id)| OldApp {
            id,
            new_id,
            files: program_files(paths, id),
            data: paths.user_data(id),
        })
        .collect()
}

fn program_files(paths: &Paths, id: &str) -> Vec<PathBuf> {
    let menu = paths.share.join("applications");
    let mut files = vec![
        paths.bin.join(id),
        paths.bin.join(format!("{id}ctl")),
        menu.join(format!("{id}.desktop")),
        menu.join(format!("io.github.aitemaa.{id}.desktop")),
    ];
    let sizes = fs::read_dir(paths.share.join("icons/hicolor"));
    for size in sizes.into_iter().flatten().flatten() {
        let icons = fs::read_dir(size.path().join("apps"));
        for icon in icons.into_iter().flatten().flatten() {
            let name = icon.file_name();
            let name = name.to_string_lossy();
            let ours = name
                .strip_prefix(id)
                .is_some_and(|rest| rest.starts_with('.'));
            if ours && (name.ends_with(".svg") || name.ends_with(".png")) {
                files.push(icon.path());
            }
        }
    }
    files.retain(|f| f.symlink_metadata().is_ok_and(|m| !m.is_dir()));
    files.sort();
    files
}
