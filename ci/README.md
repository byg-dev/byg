# Bootstrap CI

The [workflow](../.github/workflows/bootstrap.yml) requires the dedicated organization runner group `byg-bootstrap`. The labels select native macOS ARM64, Linux ARM64 and Linux x86-64. Jobs stay queued when a matching runner is unavailable. There is no GitHub-hosted fallback.

## Trust boundary

Restrict the group to the Byg repository and the exact bootstrap workflow on trusted branch refs. Verify both restrictions through GitHub before registering machines. Only the bootstrap workflow at `refs/heads/main` can use this group. Pushes to `main` and manual dispatch on `main` trigger verification. It has read-only repository access. Do not execute pull request heads or check out unreviewed code on these persistent machines. Review contributions in isolation before promotion. Check the selected repository and the allowed workflow after each group edit.

## Operations

The macOS job also runs the [PostgreSQL admission tests](../examples/admission). It checks the Homebrew PostgreSQL 17.12 tools before starting disposable clusters on private Unix sockets. Update the version check in the workflow together with a verified PostgreSQL upgrade. No database service or connection string is required. All three targets verify the policy independently of PostgreSQL.

Build the Linux image with `docker build -t byg-bootstrap:2.339.1 ci` on each architecture. For a fresh install, pipe a one-time organization runner registration token into `ci/linux-runner.sh`. The runner runs as a non-root user with a read-only root, a private named volume, temporary storage and resource limits. No host paths, Docker socket or published ports are required. The volume contains private runner state. Do not commit it, share it between runners or prune it during routine maintenance.

On macOS, install the pinned Rust toolchain, Apple Clang and the checksum-verified macOS ARM64 Actions runner. Use a private working directory containing `actions/`, `home/`, `tmp/`, `runner.sb` (from macos-runner.sb) and `start.sh` (from macos-runner.sh). Register the runner in the same restricted group with the macOS matrix label. Launch the script from that directory as a user LaunchAgent. The sandbox limits access to user files. It still permits network access. The user session and the Linux container runtime must be running.

Check group membership and busy state before servicing a runner. Keep Cargo outputs on the matching runner outside the checkout. Verify clean builds separately before releases. Never store registration tokens in the repository or workflow.
