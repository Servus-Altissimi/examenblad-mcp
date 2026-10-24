# Notes for agents

To install the server for someone, follow `SETUP.md`. This file is for changing it.

- `src/server.rs` has the tools. `src/rooster.rs`, `src/vakken.rs`, `src/content.rs`
  and `src/sitemap.rs` each read one kind of page, `src/dom.rs` is what they share.
- `Fetch` in `src/fetch.rs` is the only network call. Tests swap in a fake.
- Every URL from a caller goes through `clean_url`, which holds the paths that
  `robots.txt` disallows. Never fetch one that did not.
- One request at a time, spaced by `PACE`, no retries.
- The site changes its layout without notice. When a page yields nothing, return an
  error that says so. An empty list looks like an answer.
- `MAX_YEAR` in `src/url.rs` has to go up now and then.
- Every tool needs a test: `registration` in `tests/tools.rs` checks the list.

Before you are done:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
