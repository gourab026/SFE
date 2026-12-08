// SPDX-License-Identifier: MIT

//! Text in pictures: the Ocrs model row, then the Search text in pictures row.

use std::rc::Rc;

use super::{
    background_reader::{ReaderRowSpec, append_reader_row},
    model_row::{ModelRowSpec, append_model_row},
};
use crate::{
    services::text_recognition,
    ui::{background_readers::PICTURE_TEXT, preferences::PreferenceManager},
};

pub(super) static MODELS: ModelRowSpec = ModelRowSpec {
    title: "Recognize text in pictures",
    description: "Adds Recognize Text to the menu of pictures. It reads Latin-script text on this computer with the Ocrs models, which are downloaded only when you choose Download and checked against a pinned fingerprint.",
    licence: "%{size}. Ocrs models, trained on the HierText dataset by Google Research; CC BY-SA 4.0.",
    downloaded: "Downloaded. Recognize Text is now in the menu of pictures.",
    directory: text_recognition::directory,
    is_installed: text_recognition::is_installed,
    download_size: text_recognition::download_size,
    download: text_recognition::download,
    remove: text_recognition::remove,
};

pub(super) static READER: ReaderRowSpec = ReaderRowSpec {
    title: "Search text in pictures",
    description: "Find pictures by the words in them. SFE reads the pictures in the folders below in the background, at low priority, and keeps their text on this computer.",
    warning: "SFE will read the text in pictures in the chosen folders and keep it in a file on this computer. Pictures of ID cards, bank cards or other personal documents can end up in that file, and anyone who can read your files can read it. Turning this off deletes the file.",
    needs_models: "Download the text recognition models above first.",
    no_folders: "No folders chosen. Add a folder to read its pictures.",
    choose_folder: "Choose a folder of pictures",
    starting: "Looking for pictures…",
    reading: |progress| {
        rust_i18n::t!(
            "Reading pictures: %{read} of %{total}",
            read = progress.read,
            total = progress.total
        )
        .into_owned()
    },
    done: |count| rust_i18n::t!("Pictures read: %{count}", count = count).into_owned(),
    slot: &PICTURE_TEXT,
    enabled: PreferenceManager::picture_text_search,
    set_enabled: PreferenceManager::set_picture_text_search,
    folders: PreferenceManager::picture_text_folders,
    set_folders: PreferenceManager::set_picture_text_folders,
    models_installed: || text_recognition::is_installed(&text_recognition::directory()),
};

pub(super) fn append_picture_text(group: &gtk::Box, manager: &Rc<PreferenceManager>) {
    append_model_row(group, &MODELS);
    append_reader_row(group, &READER, manager);
}
