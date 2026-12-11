# Development

How to build, check and contribute is in
[CONTRIBUTING.md](https://github.com/BenjaminLucier/evaluate/blob/main/CONTRIBUTING.md): the
toolchain, the exact commands CI runs, and how pull requests and commit messages are written.

How each feature behaves, precisely, is in
[`spec/`](https://github.com/BenjaminLucier/evaluate/tree/main/spec): one page per feature, with
its rules and the reasons behind anything surprising. A change in behaviour changes its page in
the same pull request.

## This book

The book's source is in `docs/src`, and its examples are the programs in `examples/`, which CI
builds and lints. To preview it with live reload:

```sh
cargo install --locked mdbook@0.5.4 mdbook-mermaid@0.17.1 mdbook-katex@0.10.0
mdbook serve docs --open
```

When an example's output changes, run it with `cargo run --example <name>` and update the output
shown on its page.
