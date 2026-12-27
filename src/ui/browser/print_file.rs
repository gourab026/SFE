// SPDX-License-Identifier: MIT

//! Print… for pictures, drawn on a page here, and PDFs, which the desktop portal prints.

use std::{cell::Cell, fs::File, path::PathBuf, rc::Rc};

use ashpd::desktop::{
    ResponseError,
    print::{PrintOptions, PrintProxy},
};
use gtk::{cairo, gio, glib, prelude::*};

use super::ViewState;
use crate::{
    i18n::tr,
    model::FileEntry,
    sandbox::{self, Cancellation, MediaPreviewBackend, ParseOperation},
    ui::modal::show_error_dialog,
};

const PICTURES: [&str; 13] = [
    "jpg", "jpeg", "jpe", "png", "webp", "bmp", "gif", "tif", "tiff", "heic", "heif", "avif", "jxl",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Printed {
    Picture,
    Pdf,
}

fn printed(entry: &FileEntry) -> Option<Printed> {
    if entry.is_directory() {
        return None;
    }
    let extension = entry.location.native_path()?.extension()?.to_str()?;
    let extension = extension.to_ascii_lowercase();
    if extension == "pdf" {
        Some(Printed::Pdf)
    } else {
        PICTURES
            .contains(&extension.as_str())
            .then_some(Printed::Picture)
    }
}

pub(super) fn can_print(entry: &FileEntry) -> bool {
    printed(entry).is_some()
}

/// Where a picture goes on a page: as large as fits, in the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    x: f64,
    y: f64,
    scale: f64,
}

fn placement(page: (f64, f64), picture: (f64, f64)) -> Placement {
    let scale = (page.0 / picture.0).min(page.1 / picture.1);
    Placement {
        x: (page.0 - picture.0 * scale) / 2.0,
        y: (page.1 - picture.1 * scale) / 2.0,
        scale,
    }
}

async fn print_pdf(path: PathBuf, title: String) -> Result<(), String> {
    let file = gio::spawn_blocking(move || File::open(path))
        .await
        .map_err(|_| crate::services::UNEXPECTED_SYSTEM_ERROR.to_owned())?
        .map_err(|error| crate::services::io_error_message(&error))?;
    // The portal shows its own print window for a file it hasn't prepared. Preparing it
    // first fails in ashpd, which can't read the format a desktop answers with.
    let result = async {
        PrintProxy::new()
            .await?
            .print(None, &title, &file, PrintOptions::default())
            .await?
            .response()
    };
    match result.await {
        Ok(()) | Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(()),
        Err(error) => {
            tracing::warn!(%error, "the portal could not print");
            Err("Printing PDFs needs the desktop portal, which did not answer".to_owned())
        }
    }
}

async fn picture(path: PathBuf) -> Result<cairo::ImageSurface, String> {
    let png = gio::spawn_blocking(move || {
        sandbox::parse(
            &path,
            ParseOperation::PrintImage,
            0,
            MediaPreviewBackend::Software,
            &Cancellation::default(),
        )
    })
    .await
    .map_err(|_| crate::services::UNEXPECTED_SYSTEM_ERROR.to_owned())??;
    cairo::ImageSurface::create_from_png(&mut png.data.as_slice())
        .map_err(|_| "The picture is damaged or uses unsupported picture data".to_owned())
}

fn print_operation(picture: cairo::ImageSurface, title: &str) -> gtk::PrintOperation {
    let operation = gtk::PrintOperation::new();
    operation.set_job_name(title);
    operation.set_n_pages(1);
    operation.set_allow_async(true);
    let size = (f64::from(picture.width()), f64::from(picture.height()));
    if size.0 > size.1 {
        let page = gtk::PageSetup::new();
        page.set_orientation(gtk::PageOrientation::Landscape);
        operation.set_default_page_setup(Some(&page));
    }
    operation.connect_draw_page(move |_, context, _| {
        let place = placement((context.width(), context.height()), size);
        let drawing = context.cairo_context();
        drawing.translate(place.x, place.y);
        drawing.scale(place.scale, place.scale);
        let drawn = drawing
            .set_source_surface(&picture, 0.0, 0.0)
            .and_then(|()| drawing.paint());
        if let Err(error) = drawn {
            tracing::warn!(%error, "unable to draw the printed picture");
        }
    });
    operation
}

impl ViewState {
    pub(super) fn print_entry(self: &Rc<Self>, entry: &FileEntry) {
        let (Some(kind), Some(path)) = (
            printed(entry),
            entry.location.native_path().map(PathBuf::from),
        ) else {
            return;
        };
        let title = entry.display_name.clone();
        let overlay = self.overlay.downgrade();
        glib::spawn_future_local(async move {
            let result = match kind {
                Printed::Pdf => print_pdf(path, title).await,
                Printed::Picture => match picture(path).await {
                    Ok(picture) => run(&overlay, &print_operation(picture, &title)),
                    Err(error) => Err(error),
                },
            };
            if let (Err(error), Some(overlay)) = (result, overlay.upgrade()) {
                show_unable_to_print(&overlay, &tr(&error));
            }
        });
    }
}

fn run(
    overlay: &glib::WeakRef<gtk::Overlay>,
    operation: &gtk::PrintOperation,
) -> Result<(), String> {
    let Some(overlay) = overlay.upgrade() else {
        return Ok(());
    };
    let window = overlay.root().and_downcast::<gtk::Window>();
    let weak = overlay.downgrade();
    let reported = Rc::new(Cell::new(false));
    let done = reported.clone();
    operation.connect_done(move |operation, result| {
        if result != gtk::PrintOperationResult::Error {
            return;
        }
        if let (Some(error), Some(overlay)) = (operation.error(), weak.upgrade()) {
            done.set(true);
            show_unable_to_print(&overlay, error.message());
        }
    });
    match operation.run(gtk::PrintOperationAction::PrintDialog, window.as_ref()) {
        Err(error) if !reported.get() => Err(error.message().to_owned()),
        _ => Ok(()),
    }
}

fn show_unable_to_print(overlay: &gtk::Overlay, detail: &str) {
    show_error_dialog(overlay, &tr("Unable to print"), detail);
}

#[cfg(test)]
mod tests;
