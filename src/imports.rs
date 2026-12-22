//! Finds imports in JavaScript, TypeScript and CSS, and works out what they point to.

const READABLE: &[&str] = &[
    "js", "jsx", "ts", "tsx", "mjs", "cjs", "mts", "cts", "vue", "svelte", "astro", "css", "scss", "sass",
    "less",
];
const TRIED: &[&str] =
    &["ts", "tsx", "d.ts", "js", "jsx", "mjs", "cjs", "json", "vue", "svelte", "css", "scss", "sass", "less"];
/// What may stand right before a quoted path for it to be an import.
const KEYWORDS: &[&str] =
    &["from", "import", "require(", "import(", "@import", "@use", "@forward", "url(", "src=", "href="];

pub fn can_read(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    !path.split('/').any(|part| part == "node_modules")
        && name.rsplit_once('.').is_some_and(|(_, extension)| READABLE.contains(&extension))
}

/// Returns each imported path with its line number.
pub fn find(source: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if ["//", "*", "/*"].iter().any(|comment| trimmed.starts_with(comment)) {
            continue;
        }
        let mut rest = 0;
        while let Some(open) = line[rest..].find(['"', '\'', '`']).map(|at| at + rest) {
            let quote = &line[open..open + 1];
            let Some(close) = line[open + 1..].find(quote).map(|at| at + open + 1) else { break };
            let target = &line[open + 1..close];
            let before = line[..open].trim_end();
            // A path on its own line can be the end of `import {\n a\n} from\n "./a"`; that is rare, so skip it.
            let is_import = KEYWORDS.iter().any(|word| {
                before.strip_suffix(word).is_some_and(|start| {
                    !start.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '.')
                })
            });
            if is_import && !target.contains("${") {
                let target = target.split(['?', '#']).next().unwrap_or(target);
                found.push((target.to_string(), index + 1));
            }
            rest = close + 1;
        }
    }
    found
}

/// Every tracked path the import could mean. Empty for packages and web addresses.
pub fn resolve(file: &str, target: &str, aliases: &[(String, String)]) -> Vec<String> {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut bases = Vec::new();
    if target.starts_with("./") || target.starts_with("../") || target == "." || target == ".." {
        bases.extend(join(folder, target));
    } else if target.starts_with('/') && !target.starts_with("//") {
        // Web frameworks serve these folders from the top of the site.
        for folder in ["public", "static", ""] {
            bases.extend(join(folder, target));
        }
    } else {
        for (from, to) in aliases {
            if let Some(rest) = target.strip_prefix(from.as_str()) {
                bases.extend(join("", &format!("{to}{rest}")));
            }
        }
    }

    let mut paths = Vec::new();
    for base in bases {
        paths.push(base.clone());
        // TypeScript lets `./a.js` mean `./a.ts`.
        if let Some(stem) = base.strip_suffix(".js").or_else(|| base.strip_suffix(".jsx")) {
            paths.push(format!("{stem}.ts"));
            paths.push(format!("{stem}.tsx"));
        }
        for extension in TRIED {
            paths.push(format!("{base}.{extension}"));
        }
        for extension in TRIED {
            let index = format!("index.{extension}");
            paths.push(if base.is_empty() { index } else { format!("{base}/{index}") });
        }
        // Sass: `./colors` can mean `_colors.scss`.
        let (parent, name) = base.rsplit_once('/').map_or(("", base.as_str()), |(p, n)| (p, n));
        let slash = if parent.is_empty() { "" } else { "/" };
        paths.push(format!("{parent}{slash}_{name}.scss"));
    }
    paths
}

/// Joins and tidies a path. `None` when it leaves the repository.
fn join(folder: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(source: &str) -> Vec<String> {
        find(source).into_iter().map(|(target, _)| target).collect()
    }

    #[test]
    fn finds_imports() {
        assert_eq!(found("import A from './A'"), ["./A"]);
        assert_eq!(found("} from \"@/ui/B\";"), ["@/ui/B"]);
        assert_eq!(found("import './a.css'; const b = require('./b')"), ["./a.css", "./b"]);
        assert_eq!(found("const C = lazy(() => import('./C'))"), ["./C"]);
        assert_eq!(found("@import \"./x.css\";"), ["./x.css"]);
        assert_eq!(found("import a from './a.svg?raw'"), ["./a.svg"]);
    }

    #[test]
    fn ignores_other_text() {
        for source in ["// import A from './A'", "const a = './A'", "log('from', './A')", "import(`./${a}`)"]
        {
            assert!(found(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn resolves_paths() {
        let aliases = [("@/".to_string(), "src/".to_string())];
        assert!(resolve("src/a/b.ts", "../c", &aliases).contains(&"src/c.tsx".to_string()));
        assert!(resolve("src/a.ts", "@/ui", &aliases).contains(&"src/ui/index.ts".to_string()));
        assert!(resolve("a.ts", "./b.js", &aliases).contains(&"b.ts".to_string()));
        assert!(resolve("a.ts", "react", &aliases).is_empty());
        assert!(resolve("a.ts", "../../x", &aliases).is_empty());
    }
}
