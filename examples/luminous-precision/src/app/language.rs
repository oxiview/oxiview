//! The language belongs to one studio. Changing it preserves the active
//! screen, editor model, animation settings and the current commit phase.

use super::{LuminousLanguage, ReactiveError, StudioState};

pub(super) fn commit_text(language: LuminousLanguage, phase: u8) -> &'static str {
    match phase {
        1 => language.text("Compiling WGSL…", "正在编译 WGSL…"),
        2 => language.text("✓ Committed · 0.38ms", "✓ 已提交 · 0.38ms"),
        _ => language.text("⚡ Commit Frame", "⚡ 提交帧"),
    }
}

impl StudioState {
    pub(crate) fn lang(&self) -> LuminousLanguage {
        self.language.get().unwrap_or_default()
    }

    pub(super) fn toggle_language(&self) {
        let next = match self.lang() {
            LuminousLanguage::English => LuminousLanguage::Chinese,
            LuminousLanguage::Chinese => LuminousLanguage::English,
        };
        let phase = self.commit_phase.get().unwrap_or(0);
        let _ = self
            .commit_label
            .set_if_changed(commit_text(next, phase).to_owned());
        let _ = self.language.set(next);
    }

    pub(super) fn set_commit_phase(&self, phase: u8) -> Result<(), ReactiveError> {
        self.commit_phase.set(phase)?;
        self.commit_label
            .set(commit_text(self.lang(), phase).to_owned())
    }
}

#[cfg(target_arch = "wasm32")]
impl super::Host {
    /// Keep the browser's document language in step with the mounted window.
    pub(crate) fn observe_language(
        &self,
        mut update: impl FnMut(LuminousLanguage) -> Result<(), ReactiveError> + 'static,
    ) -> Result<(), ReactiveError> {
        let language = self.state.language;
        self._scope.run(|| {
            oxiview::effect(move || update(language.get()?))?;
            Ok(())
        })
    }
}
