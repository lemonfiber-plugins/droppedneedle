# DroppedNeedle for lemonfiber

**Watches for music and fetches it, in Lidarr's stead.** This plugin adds
[DroppedNeedle](https://github.com/DroppedNeedle/DroppedNeedle) as the stack's music
curator. The bundle neither ships nor offers it: you install it from this repository.

## How lemonfiber carries it

This repository holds DroppedNeedle's manifest and the adapter that speaks lemonfiber's
`music.curate`, `library.curate` and `indexer.pull` contracts in front of it: a Rust crate built on the
core's adapter kit, into the image `ghcr.io/lemonfiber-plugins/droppedneedle`,
published from every commit on `main` and from each tag the release train cuts.

On its first call the adapter makes DroppedNeedle's first run as the administrator
`lemonfiber`, with the password lemonfiber minted for it, has DroppedNeedle make an API
key with full access, and keeps that key in its own configuration directory. The key
answers for that password alone: with another one the adapter signs in again, makes a
new key and has DroppedNeedle revoke each earlier key made for the adapter. A password
DroppedNeedle refused is presented again only for an act of the operator, once
DroppedNeedle did not answer in between, or ten minutes later. Where a first run was
made by somebody else, the adapter refuses rather than take it over.

A member finds albums and artists in MusicBrainz through DroppedNeedle's search, each
named by its MusicBrainz id. Asking for an album makes one request, which DroppedNeedle
searches for at once. Asking for an artist follows it with its later albums fetched,
and asks in one batch for every album of its discography already out that the library
neither holds nor has asked for. Removing an album deletes it and its files, or takes
back the ask where the library does not hold it yet; removing an artist unfollows it
and removes every album of it the library holds. Its files move to DroppedNeedle's recycle
bin, a `.recycle` folder in the library folder unless another is set, and take up the same
space there until DroppedNeedle empties it.

Asked where the files are that removing an album or an artist deletes, the adapter names
each one. DroppedNeedle says where a file is only in the preview of what organizing an
album would change, so the adapter has it make that preview, reads the files from it and
discards it. The preview changes no file, and stays listed as cancelled in DroppedNeedle's
history of its library management. Where DroppedNeedle makes none in eight seconds, or
leaves a file out, the adapter answers that it is not known where they are.

DroppedNeedle files every download into the first of its library folders it manages by
itself, so that folder is the one root folder a request may name. Registering a music
root folder adds a folder DroppedNeedle manages by itself, keeping every other library
setting as it was.

DroppedNeedle holds one SABnzbd and one NZBGet, and lemonfiber sets them. A client
spoken to as `sabnzbd`, with an API key, is set as its SABnzbd and answers as `sabnzbd`;
one spoken to as `nzbget`, with a username and password, is set as its NZBGet and
answers as `nzbget`. Registering one turns it on with lemonfiber's category and sets its
downloads folder to the one lemonfiber hands it, the folder that category's completed
downloads land in, so DroppedNeedle imports what the client finished; every other setting
of it is kept as it was. A client handed no such folder is refused, naming the cure: a
lemonfiber that hands it, one knowing `library.curate` at minor 10, which an older one
refuses this plugin's manifest for by name. New downloads go to SABnzbd where it is set
and on, else to NZBGet. A torrent client is refused: DroppedNeedle downloads no torrents.

DroppedNeedle searches Usenet through the Prowlarr or NZBHydra2 lemonfiber names to it,
over `indexer.pull`. A Prowlarr is set as its one Prowlarr connection, switched on with
its address and key, and made the search backend. An NZBHydra2 is a Newznab indexer of its
own, named after it and ending `(lemonfiber)`, saved over in place when lemonfiber names
it again; every other indexer is the operator's and left as it is. DroppedNeedle asks
either at every search, so reading its indexers again asks nothing of it.

## What it answers unsupported

DroppedNeedle's API has no equivalent for these, so the adapter answers them
unsupported rather than reach into its database or files:

- choosing a music format, and its download policy, set in its own settings;
- searching for upgrades and reading what is below the cutoff;
- custom formats, hard links, carrying records, the queue and probing releases;
- every operation on a numbered title, and recounting events to an address;
- counting indexers where DroppedNeedle searches through Prowlarr.

## What is here

| Path | What it is |
| --- | --- |
| `plugin.toml` | The plugin's manifest |
| `Cargo.toml`, `src/` | The adapter, built on `lemonfiber-adapter-kit` |
| `Dockerfile` | The adapter's image |
| `recordings/` | What the pinned DroppedNeedle answered each proof |
| `conformance/library.curate@1/` | The adapter's answer to each conformance case, in front of the pinned DroppedNeedle |
| `conformance/music.curate@1/` | The adapter's answer to each conformance case, in front of the pinned DroppedNeedle |
| `targets.toml` | The lemonfiber its checks run against, and the core the adapter is built on |
| `proofs.json` | What those checks said, committed |
| `status.toml` | The requirements this repository holds |

## Checks

The plugin verdict is one job of spec's
[`first-party-plugin`](https://github.com/lemonfiber/spec/blob/main/.github/workflows/first-party-plugin.yml)
workflow: the manifest as the lemonfiber `targets.toml` names reads it, every proof
against its recording, and every pinned digest. `rust.yml` holds the adapter to its
format, lints, tests, every line covered and its dependency policy. This repository
holds no Python of its own. `just ci` runs the gates that need nothing but this tree.

## Licence

The adapter and the data in this repository are under the licence in `LICENSE`.
DroppedNeedle itself is under the GNU Affero General Public License v3.0 or later and
is not distributed here: this repository names an image, it does not contain one.
