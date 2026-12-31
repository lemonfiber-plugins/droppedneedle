//! What this adapter offers of each contract it speaks: every operation but those DroppedNeedle never
//! does, each named with why.

use lemonfiber_contract::capabilities::{indexer, library, music};
use lemonfiber_contract::{Named, Reasoned, Spoken};

use super::curating::{
    MUSIC_ALONE, NOT_RECOUNTED, NO_FORMATS, NO_FORMAT_CHOICE, NO_HARDLINKS, NO_QUEUE, NO_RECORDS,
    NO_REGRAB, NO_RELEASES, NO_UPGRADES,
};

/// The minor of `indexer.pull` it knows every operation and field up to.
const PULL_MINOR: u32 = 1;

/// The minor of `library.curate` it knows every operation and field up to.
const LIBRARY_MINOR: u32 = lemonfiber_ports::service::TEXT_IDS;

/// The minor of `music.curate` it knows every operation and field up to.
const MUSIC_MINOR: u32 = 3;

/// Each operation of `library.curate` DroppedNeedle never does.
const NOT_CURATED: &[Reasoned] = &[
    never(library::curate::lookup::OPERATION, MUSIC_ALONE),
    never(library::curate::add_plan::OPERATION, MUSIC_ALONE),
    never(library::curate::add::OPERATION, MUSIC_ALONE),
    never(library::curate::catalogued::OPERATION, MUSIC_ALONE),
    never(library::curate::held_title::OPERATION, MUSIC_ALONE),
    never(library::curate::request::OPERATION, MUSIC_ALONE),
    never(library::curate::remove::OPERATION, MUSIC_ALONE),
    never(library::curate::files::OPERATION, MUSIC_ALONE),
    never(library::curate::delete_files::OPERATION, MUSIC_ALONE),
    never(library::curate::search_upgrades::OPERATION, NO_UPGRADES),
    never(library::curate::cutoff_unmet::OPERATION, NO_UPGRADES),
    never(library::curate::custom_formats::OPERATION, NO_FORMATS),
    never(library::curate::remove_custom_format::OPERATION, NO_FORMATS),
    never(library::curate::matched::OPERATION, NO_FORMATS),
    never(library::curate::hardlinks::OPERATION, NO_HARDLINKS),
    never(library::curate::set_hardlinks::OPERATION, NO_HARDLINKS),
    never(library::curate::records::OPERATION, NO_RECORDS),
    never(library::curate::carry::OPERATION, NO_RECORDS),
    never(library::curate::queue::OPERATION, NO_QUEUE),
    never(library::curate::probe_releases::OPERATION, NO_RELEASES),
    never(
        library::curate::apply_music_format::OPERATION,
        NO_FORMAT_CHOICE,
    ),
    never(library::curate::unqueue::OPERATION, NO_REGRAB),
    never(library::curate::grab::OPERATION, NO_REGRAB),
    never(library::curate::events::OPERATION, NOT_RECOUNTED),
];

/// Each operation of `library.curate` no recording shows.
const NOT_COUNTED: &[Reasoned] = &[Reasoned {
    operation: library::curate::indexer_count::OPERATION,
    why: "Its count is of DroppedNeedle's own indexers, and the recording has it search through Prowlarr",
}];

/// Each operation of `music.curate` no recording shows.
const NOT_ASKED: &[Reasoned] = &[Reasoned {
    operation: music::curate::request::OPERATION,
    why:
        "The cases ask without a search, and DroppedNeedle searches for everything it is asked for",
}];

/// Each contract this adapter speaks, and what it offers of it.
pub(crate) const SPEAKS: &[Spoken] = &[
    indexer::pull::speaking(PULL_MINOR),
    library::curate::speaking(LIBRARY_MINOR)
        .without(NOT_CURATED)
        .unshown(NOT_COUNTED),
    music::curate::speaking(MUSIC_MINOR).unshown(NOT_ASKED),
];

/// `operation`, refused whatever is asked, with `why`.
const fn never(operation: Named, why: &'static str) -> Reasoned {
    Reasoned { operation, why }
}
