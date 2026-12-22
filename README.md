# casetrap

**Finds file name case mistakes that work on Mac and Windows but break on Linux.**

[![CI](https://github.com/Ibeneme/casetrap/actions/workflows/ci.yml/badge.svg)](https://github.com/Ibeneme/casetrap/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

```console
$ casetrap
Imports that will not be found on Linux:
  src/App.tsx:1  './components/navbar' but the file is src/components/Navbar.tsx
```

`import './navbar'` finds `Navbar.tsx` on your laptop. On a Linux build server it does not, and the deploy fails. `casetrap` catches that before you push.

It finds three traps:

1. **Imports with the wrong case** in JavaScript, TypeScript, Vue, Svelte, Astro and CSS.
2. **Files or folders whose names differ only by case**, which cannot both exist on Mac or Windows.
3. **Renames git missed**, where you changed `Button.tsx` to `button.tsx` but git kept the old name.

## Install

You need [Rust 1.85 or newer](https://rustup.rs), and git. It is one small program with no other crates.

```sh
cargo install --locked --git https://github.com/Ibeneme/casetrap
```

## Usage

```sh
casetrap                      # check the current repository
casetrap path/to/repo         # check another one
casetrap --alias @/=app/      # tell it where an import alias points
```

### In GitHub Actions

```yaml
- uses: actions/checkout@v7
- run: cargo install --locked --git https://github.com/Ibeneme/casetrap
- run: casetrap
```

Exit codes: `0` fine, `1` problems found, `2` something went wrong.

By default `@/` and `~/` are tried as both `src/` and the top of the repository.

## Limits

- Paths such as `/logo.png` are looked up in `public/`, `static/` and the top of the repository.
- Run it from the top of a git repository. It checks files git knows about, so `git add` new files first.
- It does not read aliases from `tsconfig.json`. Use `--alias` for those.
- Imports that match nothing at all are left to your compiler.

## Related tools

- [git-grump](https://github.com/Ibeneme/git-grump) grades your commit messages, and grumbles about the bad ones
- [envowed](https://github.com/Ibeneme/envowed) finds undocumented environment variables
- [git-stray](https://github.com/Ibeneme/git-stray) finds work that exists only on your computer
- [git-heavy](https://github.com/Ibeneme/git-heavy) finds what makes a repository big
- [localegap](https://github.com/Ibeneme/localegap) finds missing translations
- [mdsnag](https://github.com/Ibeneme/mdsnag) finds broken links in Markdown

## Contributing

Bug reports and pull requests are welcome. Please run this first:

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

## License

[MIT](LICENSE)
