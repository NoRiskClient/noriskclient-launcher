use std::sync::Arc;

use super::Engine;

impl Engine {
    fn emitter(&self) -> crate::edits::Emit {
        let events = self.events.clone();
        Arc::new(move |event| {
            let _ = events.send(event);
        })
    }

    pub(super) fn prepare_preview(&self, request: norisk_ipc::AudioPreviewRequest) {
        crate::edits::prepare_preview(self.emitter(), request);
    }

    pub(super) fn export_vertical(&self, request: norisk_ipc::ExportVerticalRequest) {
        crate::edits::export_vertical(self.emitter(), request);
    }

    pub(super) fn export_gif(&self, request: norisk_ipc::ExportGifRequest) {
        crate::edits::export_gif(self.emitter(), request);
    }

    pub(super) fn trim_clip(&self, request: norisk_ipc::TrimClipRequest) {
        crate::edits::trim_clip(self.emitter(), request);
    }
}
