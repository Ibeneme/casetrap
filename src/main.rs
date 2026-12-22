mod imports;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "\
casetrap: finds file name case mistakes that work on Mac and Windows but break on Linux.

USAGE:
    casetrap [OPTIONS] [FOLDER]

FOLDER must be the top of a git repository [default: .]

OPTIONS:
    -a, --alias <A=B>  Import alias, such as @/=src/ [default: @/ and ~/ as src/ or the root]
    -h, --help         Show this help
    -V, --version      Show the version

EXIT CODES:
    0  no traps    1  problems found    2  something went wrong
";

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("casetrap: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let mut folder: Option<PathBuf> = None;
    let mut aliases: Vec<(String, String)> = Vec::new();
    let mut args = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-a" | "--alias" => {
                let value = args.next().ok_or("--alias needs a value such as @/=src/")?;
                let (from, to) = value.split_once('=').ok_or("--alias needs a value such as @/=src/")?;
                aliases.push((from.to_string(), to.trim_start_matches("./").to_string()));
            }
            "-h" | "--help" => return print(HELP).map(|()| true),
            "-V" | "--version" => {
                return print(concat!("casetrap ", env!("CARGO_PKG_VERSION"), "\n")).map(|()| true)
            }
            other if other.starts_with('-') => return Err(format!("unknown option '{other}'")),
            path if folder.is_none() => folder = Some(PathBuf::from(path)),
            _ => return Err("give only one folder".into()),
        }
    }
    if aliases.is_empty() {
        for from in ["@/", "~/"] {
            for to in ["src/", ""] {
                aliases.push((from.into(), to.into()));
            }
        }
    }
    let root = folder.unwrap_or_else(|| PathBuf::from("."));
    let tracked = tracked_files(&root)?;

    let mut out = String::new();
    let clashes = clashes(&tracked);
    if !clashes.is_empty() {
        out.push_str("Same name, different case (only one can exist on Mac and Windows):\n");
        for names in &clashes {
            let _ = writeln!(out, "  {}", names.join("  and  "));
        }
    }
    let renamed = renamed_on_disk(&root, &tracked, &clashes);
    if !renamed.is_empty() {
        out.push_str("Renamed on disk, but git still has the old case:\n");
        for (git, disk) in &renamed {
            let _ = writeln!(out, "  git has {git}, disk has {disk}");
        }
        out.push_str("  Fix each one with: git mv --force <git name> <disk name>\n");
    }
    let wrong = wrong_imports(&root, &tracked, &aliases);
    if !wrong.is_empty() {
        out.push_str("Imports that will not be found on Linux:\n");
        for line in &wrong {
            let _ = writeln!(out, "  {line}");
        }
    }

    let clean = out.is_empty();
    if clean {
        let _ = writeln!(out, "No traps. {} files checked.", tracked.len());
    }
    print(&out)?;
    Ok(clean)
}

/// What git has is what Linux will get, so git is the source of truth.
fn tracked_files(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(reason.trim().trim_start_matches("fatal: ").to_string());
    }
    let files: BTreeSet<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    Ok(files.into_iter().collect())
}

/// Files or folders whose paths differ only by case.
fn clashes(tracked: &[String]) -> Vec<Vec<String>> {
    let mut groups: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for path in tracked {
        // Every parent folder, then the file itself.
        for (at, _) in path.match_indices('/').chain([(path.len(), "")]) {
            let part = &path[..at];
            groups.entry(part.to_lowercase()).or_default().insert(part);
        }
    }
    let clashing: BTreeMap<&str, &BTreeSet<&str>> = groups
        .iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(key, names)| (key.as_str(), names))
        .collect();
    clashing
        .iter()
        // A clash in a parent folder already explains the ones below it.
        .filter(|(key, _)| !key.match_indices('/').any(|(at, _)| clashing.contains_key(&key[..at])))
        .map(|(_, names)| names.iter().map(|name| name.to_string()).collect())
        .collect()
}

/// On Mac and Windows, git often misses a rename that only changes case.
fn renamed_on_disk(root: &Path, tracked: &[String], clashes: &[Vec<String>]) -> Vec<(String, String)> {
    let mut listings: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut exact: HashMap<String, HashSet<String>> = HashMap::new();
    let mut found = BTreeSet::new();
    for path in tracked {
        if clashes.iter().flatten().any(|c| path == c || path.starts_with(&format!("{c}/"))) {
            continue;
        }
        let mut parent = String::new();
        for part in path.split('/') {
            if !exact.contains_key(&parent) {
                let names: Vec<String> = fs::read_dir(root.join(&parent))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect();
                listings.insert(
                    parent.clone(),
                    names.iter().map(|name| (name.to_lowercase(), name.clone())).collect(),
                );
                exact.insert(parent.clone(), names.into_iter().collect());
            }
            let git = if parent.is_empty() { part.to_string() } else { format!("{parent}/{part}") };
            if !exact[&parent].contains(part) {
                if let Some(disk) = listings[&parent].get(&part.to_lowercase()) {
                    let disk = if parent.is_empty() { disk.clone() } else { format!("{parent}/{disk}") };
                    found.insert((git, disk));
                }
                break;
            }
            parent = git;
        }
    }
    found.into_iter().collect()
}

fn wrong_imports(root: &Path, tracked: &[String], aliases: &[(String, String)]) -> Vec<String> {
    let exact: HashSet<&str> = tracked.iter().map(String::as_str).collect();
    let mut any_case: HashMap<String, &str> = HashMap::new();
    for path in tracked {
        any_case.entry(path.to_lowercase()).or_insert(path);
    }
    let mut lines = Vec::new();
    for file in tracked.iter().filter(|file| imports::can_read(file)) {
        let Ok(bytes) = fs::read(root.join(file)) else { continue };
        let source = String::from_utf8_lossy(&bytes);
        for (target, line) in imports::find(&source) {
            let options: Vec<String> = imports::resolve(file, &target, aliases);
            if options.iter().any(|path| exact.contains(path.as_str())) {
                continue;
            }
            if let Some(real) = options.iter().find_map(|path| any_case.get(&path.to_lowercase())) {
                lines.push(format!("{file}:{line}  '{target}' but the file is {real}"));
            }
        }
    }
    lines
}

/// Like `print!`, but piping into `head` ends quietly instead of crashing.
fn print(text: &str) -> Result<(), String> {
    match io::stdout().lock().write_all(text.as_bytes()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_clash_is_reported_once() {
        let tracked = ["src/UI/a.ts", "src/ui/a.ts", "src/ui/b.ts", "README.md"].map(String::from);
        assert_eq!(clashes(&tracked), [["src/UI", "src/ui"]]);
        assert!(clashes(&["a.ts", "b.ts"].map(String::from)).is_empty());
    }
}
