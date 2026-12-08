// SPDX-License-Identifier: MIT

//! Search by meaning: the sentence model row, then the reader row.

use std::rc::Rc;

use super::{
    background_reader::{ReaderRowSpec, append_reader_row},
    model_row::{ModelRowSpec, append_model_row},
};
use crate::{
    services::meaning_model,
    ui::{background_readers::MEANING, preferences::PreferenceManager},
};

pub(super) static MODEL: ModelRowSpec = ModelRowSpec {
    title: "Meaning model",
    description: "Lets search find files by what they are about, not only by their exact words. The model runs on this computer; it is downloaded only when you choose Download and checked against a pinned fingerprint.",
    licence: "%{size}. all-MiniLM-L6-v2 by sentence-transformers; Apache 2.0. Works best in English.",
    downloaded: "Downloaded. Turn on Search by meaning below.",
    directory: meaning_model::directory,
    is_installed: meaning_model::is_installed,
    download_size: meaning_model::download_size,
    download: meaning_model::download,
    remove: meaning_model::remove,
};

pub(super) static READER: ReaderRowSpec = ReaderRowSpec {
    title: "Search by meaning",
    description: "Shows related files under the name matches in the search window. SFE reads file names where search looks, and the text of documents in the folders below, in the background at low priority.",
    warning: "SFE will read the names of your files and the text of documents in the chosen folders, and keep a summary of their meaning in a file on this computer. The file holds no text, but it can hint at what your documents are about to anyone who can read your files. Turning this off deletes the file.",
    needs_models: "Download the meaning model above first.",
    no_folders: "No folders chosen. Only file names are read.",
    choose_folder: "Choose a folder of documents",
    starting: "Looking for files…",
    reading: |progress| {
        rust_i18n::t!(
            "Reading files: %{read} of %{total}",
            read = progress.read,
            total = progress.total
        )
        .into_owned()
    },
    done: |count| rust_i18n::t!("Files read: %{count}", count = count).into_owned(),
    slot: &MEANING,
    enabled: PreferenceManager::meaning_search,
    set_enabled: PreferenceManager::set_meaning_search,
    folders: PreferenceManager::meaning_search_folders,
    set_folders: PreferenceManager::set_meaning_search_folders,
    models_installed: || meaning_model::is_installed(&meaning_model::directory()),
};

pub(super) fn append_meaning_search(group: &gtk::Box, manager: &Rc<PreferenceManager>) {
    append_model_row(group, &MODEL);
    append_reader_row(group, &READER, manager);
}

#[cfg(test)]
mod tests;
