# AGENTS.md — lemonfiber-plugins/droppedneedle

> **Start at the roadmap and board on [lemonfiber.app](https://lemonfiber.app),
> rendered from the report of where every unreleased version stands. Then the
> rules** every repository shares:
> [working in the repositories](https://github.com/lemonfiber/spec/blob/main/50-governance/working-in-the-repositories.md)
> and [the rules for agents](https://github.com/lemonfiber/spec/blob/main/50-governance/ai-contributors.md).
> This file holds only what is true of this repository.

## What this repo is

DroppedNeedle as a first-party lemonfiber plugin, the substitute that proves
`music.curate` in Lidarr's stead: `plugin.toml` and the adapter that speaks the
`library.curate@1` and `music.curate@1.1` contracts in front of it. The adapter is the
Rust crate at the root, built on `lemonfiber-adapter-kit` from the core at the commit
`Cargo.toml` pins, into the image the `Dockerfile` builds. `release.yml` publishes that
image from every commit on `main` and from the train's tag.

## The rules you cannot break

- **The plugin id is the service's id** (`ARCH-R266`).
- **The adapter makes DroppedNeedle's first run** as the administrator `lemonfiber`,
  with the password lemonfiber minted, or signs in as it where that run was made
  earlier; it then has DroppedNeedle make a key with full access and keeps that key,
  readable by the adapter alone, in its configuration directory. A first run somebody
  else made is refused, never taken over.
- **Every reference is a MusicBrainz id**, of a release group for an album and of an
  artist for an artist. Covers are left out: DroppedNeedle's search answers none.
- **An ask always searches.** An album is one request; an artist is followed with its
  later albums fetched, and every album of its discography already out that the
  library neither holds nor has asked for is asked for in one batch.
- **There is one quality profile and one metadata profile, both `1`**, and the one
  root folder a request may name is the first library folder DroppedNeedle manages by
  itself, where it files every download.
- **What DroppedNeedle's API cannot do is answered unsupported**, never covered by
  writing its database or its files.
- **Every service declares `reaches` and `asks_for`** (`ARCH-R270`).
- **No Python here.** The reader is spec's `first-party-plugin` workflow's.
- **No `unwrap`, `expect`, `panic` or indexing** outside tests. The lints in
  `Cargo.toml` are the core's.
- **The core's crates move with the train.** The `rev` in `Cargo.toml` is the core
  commit `targets.toml` names, the same for every `lemonfiber-*` crate.
- **Moving DroppedNeedle's digest** means recording every response again against the
  new image.
