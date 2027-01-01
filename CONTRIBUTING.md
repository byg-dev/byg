# Contributing to Byg

Byg has an [experimental bootstrap compiler](bootstrap/README.md). Run `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` before submitting a compiler change. Include independent expectations for valid and rejected programs. Public pull requests do not run on the project's private hardware.

[Open an issue](https://github.com/byg-dev/byg/issues/new) or propose a documentation change. Start with the [design record](docs/README.md) and [roadmap](ROADMAP.md).

## What makes a useful proposal?

1. Show a short example and the intent a reader should understand.
2. Give the expected behavior and a nearby example that must be rejected.
3. Identify the rule involved, the diagnostic a developer should see and the test that would settle it.
4. Explain the effect on existing programs, public contracts, performance and incremental checks where relevant.

For example, consider two requests with the same idempotency key and different buyers. Which identity scopes the key? What can either caller learn? What must survive a crash? An answer with a reproducible timeline is more useful than a new keyword alone.

Keep proposals distinct from accepted decisions and measured results. Use synthetic data. Keep credentials, private logs and customer data out of public issues and examples.

The project is licensed under [Apache 2.0](LICENSE). Contribution governance and release procedures are still being designed.
