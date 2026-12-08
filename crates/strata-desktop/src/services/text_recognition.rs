// SPDX-License-Identifier: MIT

//! Text recognition in pictures with the Ocrs models, which SFE downloads only when the
//! user asks. The models are pinned by URL, size and SHA-256 like downloaded fonts.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use image::{ImageReader, Limits, imageops::FilterType};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};

use super::pinned_download::{self, Pin};
pub use super::pinned_download::{DownloadCancel, DownloadError};

pub struct ModelFile {
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

const DETECTION: ModelFile = ModelFile {
    file: "text-detection.onnx",
    url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
    size: 2_499_479,
    sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
};

const RECOGNITION: ModelFile = ModelFile {
    file: "text-recognition.onnx",
    url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
    size: 9_713_177,
    sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
};

pub const MODELS: [ModelFile; 2] = [DETECTION, RECOGNITION];

/// Pictures are scaled down to this longest side before recognition.
const LONGEST_SIDE: u32 = 4096;
const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_SIDE: u32 = 20_000;

#[derive(Debug)]
pub enum RecognitionError {
    NotInstalled,
    /// The picture could not be read or decoded; the detail is untranslated.
    Unreadable(String),
    /// The engine failed; the detail is untranslated.
    Failed(String),
}

pub fn directory() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("models")
        .join("ocrs")
}

pub fn download_size() -> u64 {
    MODELS.iter().map(|model| model.size).sum()
}

/// Whether every model is present at its pinned size.
pub fn is_installed(directory: &Path) -> bool {
    MODELS.iter().all(|model| {
        directory
            .join(model.file)
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == model.size)
    })
}

/// Downloads both models into `directory`; `progress` receives bytes done and the total.
/// On any failure the models are removed again.
pub fn download(
    directory: &Path,
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    fs::create_dir_all(directory)?;
    let agent = pinned_download::agent(cancel);
    let total = download_size();
    let mut done = 0;
    let result = MODELS.iter().try_for_each(|model| {
        let pin = Pin {
            url: model.url,
            size: model.size,
            sha256: model.sha256,
        };
        pinned_download::fetch(
            &agent,
            pin,
            &directory.join(model.file),
            cancel,
            &mut |bytes| {
                progress(done + bytes, total);
            },
        )?;
        done += model.size;
        Ok(())
    });
    if result.is_err() {
        let _ = remove(directory);
    }
    result
}

/// Deletes the models; files already gone are fine.
pub fn remove(directory: &Path) -> io::Result<()> {
    for model in &MODELS {
        match fs::remove_file(directory.join(model.file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// The text in the picture at `path`, one line per recognized line of text.
pub fn recognize(models: &Path, path: &Path) -> Result<String, RecognitionError> {
    if !is_installed(models) {
        return Err(RecognitionError::NotInstalled);
    }
    let picture = decode(path)?;
    let load = |model: &ModelFile| {
        rten::Model::load_file(models.join(model.file))
            .map_err(|error| RecognitionError::Failed(error.to_string()))
    };
    let engine = OcrEngine::new(OcrEngineParams {
        detection_model: Some(load(&DETECTION)?),
        recognition_model: Some(load(&RECOGNITION)?),
        ..Default::default()
    })
    .map_err(|error| RecognitionError::Failed(error.to_string()))?;
    let failed = |error: ocrs::OcrError| RecognitionError::Failed(error.to_string());
    let source = ImageSource::from_bytes(picture.as_raw(), picture.dimensions())
        .map_err(|error| RecognitionError::Failed(error.to_string()))?;
    let input = engine.prepare_input(source).map_err(failed)?;
    let text = engine.get_text(&input).map_err(failed)?;
    Ok(text.trim().to_owned())
}

fn decode(path: &Path) -> Result<image::RgbImage, RecognitionError> {
    let unreadable =
        |error: &dyn std::fmt::Display| RecognitionError::Unreadable(error.to_string());
    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|error| unreadable(&error))?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let picture = reader.decode().map_err(|error| unreadable(&error))?;
    let (width, height) = (picture.width(), picture.height());
    let picture = if width.max(height) > LONGEST_SIDE {
        picture.resize(LONGEST_SIDE, LONGEST_SIDE, FilterType::Triangle)
    } else {
        picture
    };
    Ok(picture.into_rgb8())
}

#[cfg(test)]
mod tests;
