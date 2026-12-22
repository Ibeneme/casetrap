use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

struct Repo(PathBuf);

impl Repo {
    fn new(files: &[(&str, &str)]) -> Repo {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("casetrap-{}-{number}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let repo = Repo(root);
        for (name, text) in files {
            let path = repo.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        repo.git(&["init", "--quiet"], "");
        repo.git(&["add", "--all"], "");
        repo
    }

    fn git(&self, args: &[&str], input: &str) -> String {
        let mut child = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    /// Adds a path to git without needing a disk that can hold both cases.
    fn index(&self, path: &str) {
        let id = self.git(&["hash-object", "-w", "--stdin"], "x");
        self.git(
            &["-c", "core.ignorecase=false", "update-index", "--index-info"],
            &format!("100644 {id}\t{path}\n"),
        );
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let output =
            Command::new(env!("CARGO_BIN_EXE_casetrap")).current_dir(&self.0).args(args).output().unwrap();
        (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap())
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn finds_an_import_with_the_wrong_case() {
    let repo = Repo::new(&[
        ("src/App.tsx", "import Navbar from './components/navbar'\nimport x from './gone'\n"),
        ("src/pages/Home.tsx", "import N from '@/components/Navbar'\nimport M from '@/Components/Navbar'\n"),
        ("src/components/Navbar.tsx", ""),
    ]);
    let (code, text) = repo.run(&[]);
    assert_eq!(code, 1);
    assert!(
        text.contains("src/App.tsx:1  './components/navbar' but the file is src/components/Navbar.tsx"),
        "{text}"
    );
    assert!(text.contains("src/pages/Home.tsx:2"), "{text}");
    assert_eq!(text.lines().count(), 3, "{text}");
}

#[test]
fn a_clean_project_passes() {
    let repo = Repo::new(&[("a.ts", "import { b } from './b'\nimport react from 'react'\n"), ("b.ts", "")]);
    assert_eq!(repo.run(&[]).0, 0);
}

#[test]
fn finds_names_that_differ_only_by_case() {
    let repo = Repo::new(&[("Logo.svg", "")]);
    repo.index("logo.svg");
    let (code, text) = repo.run(&[]);
    assert_eq!(code, 1);
    assert!(text.contains("Logo.svg  and  logo.svg"), "{text}");
}

#[test]
fn finds_a_rename_git_missed() {
    let repo = Repo::new(&[("src/Button.tsx", "")]);
    fs::rename(repo.0.join("src/Button.tsx"), repo.0.join("src/tmp")).unwrap();
    fs::rename(repo.0.join("src/tmp"), repo.0.join("src/button.tsx")).unwrap();
    let (code, text) = repo.run(&[]);
    assert_eq!(code, 1);
    assert!(text.contains("git has src/Button.tsx, disk has src/button.tsx"), "{text}");
}

#[test]
fn bad_input_is_an_error() {
    let repo = Repo::new(&[]);
    assert_eq!(repo.run(&["--nope"]).0, 2);
    assert_eq!(repo.run(&["--alias", "oops"]).0, 2);
    assert_eq!(repo.run(&["missing-folder"]).0, 2);
}

#[test]
fn finds_public_images_with_the_wrong_case() {
    let repo = Repo::new(&[
        (
            "src/App.jsx",
            "<img src=\"/img/logo.png\" />\n<img src=\"/img/Hero.png\" />\n<a href=\"/about\">x</a>\n",
        ),
        ("public/img/Logo.png", ""),
        ("public/img/Hero.png", ""),
    ]);
    let (code, text) = repo.run(&[]);
    assert!(
        code == 1 && text.contains("src/App.jsx:1  '/img/logo.png' but the file is public/img/Logo.png"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 2, "{text}");
}
