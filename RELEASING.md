# Releasing pandablack

One version for both crates, SemVer and plain (`0.1.0`), tagged `vVERSION`.
While it is 0.x, a change that breaks the library's API or the command takes a
new minor version.

A release is:

- the crates `pandablack` and `pandablack-cli` on crates.io;
- a GitHub release with `SHA256SUMS` and the command for linux-64,
  linux-aarch64, linux-64-musl, linux-aarch64-musl, osx-64, osx-arm64,
  win-64 and win-arm64 (`pandablack-VERSION-PLATFORM.tar.gz`).

The Linux archives are built by CI's `linux` jobs, which the release takes as
they are: the glibc ones in `manylinux_2_28` (glibc 2.28), the musl ones
static, in `musllinux_1_2`, with mimalloc (the images by digest, in
`scripts/linux-container`; the musl ones carry `MUSL-NOTICES.md` too).
`scripts/check-linux` checks both and runs them in older and newer systems;
`scripts/linux-binaries OUT` does the same here, with podman or docker, for
this machine's architecture.

panir and pandadown must be on crates.io first, at the versions `Cargo.toml`
asks for.

## pandadown

`Cargo.toml` takes pandadown by path (`../pandadown`, so that it and this are
changed together) and by version (what a published crate takes). The version
must accept the one beside: a new minor version of pandadown needs the
requirement raised here. CI checks out the commit in `.github/pandadown-rev`;
for a release it must be the commit of pandadown's tag for its version, which
the workflow checks.

## One-time setup (needs the accounts)

- In the repository's settings, create the environment `crates` (optionally
  with required reviewers, to approve each release).
- crates.io's trusted publishing needs the crates to exist: publish the first
  version by hand (`cargo publish --workspace`, with a token from crates.io,
  pandadown checked out beside at the pinned commit), then in the settings of
  **each** crate, "Trusted Publishing": owner `ickc`, repository
  `pandablack`, workflow `release.yml`, environment `crates`.

## Each release

1. Set the version in `Cargo.toml` (`workspace.package`, and the
   `pandablack` requirement in `crates/pandablack-cli/Cargo.toml`), `cargo
   update --workspace` (for `Cargo.lock`), put pandadown's released commit in
   `.github/pandadown-rev`, and give `CHANGELOG.md` its entry, `## VERSION
   (date)`, which is the release's text. Commit, push; wait for CI.
2. Rehearse: run the "Release" workflow by hand (`gh workflow run Release`).
   It builds, checks and packs everything and publishes nothing.
3. `git tag vVERSION && git push origin vVERSION`. The workflow checks that the
   tag is the crates' version, runs CI, publishes to crates.io, then makes the
   GitHub release. A version crates.io already has, and a GitHub release that
   already exists, are left.

`cargo install --locked pandablack-cli` installs the command with the
pandadown it was tested with.
