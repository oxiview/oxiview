//! Keeps single-line editor hints separate from committed and marked text.

use super::{Editor, EditorNode, NodeId, Rc, UiError, UiTree, View};

impl View {
    /// Displays the first line of `text` when the editable view and its preedit are empty.
    /// The hint uses the effective window palette's muted text color.
    pub fn editor_placeholder(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_editor_placeholder(id, text).map(|_| ())
        }));
        self
    }
}

impl UiTree {
    /// Sets the single-line hint for a mounted editor. An empty first line clears the hint.
    /// Returns whether the hint changed. The editor's source, selection and IME geometry
    /// are independent of the hint.
    ///
    /// # Errors
    /// Returns an error for a stale node or a node without an editor.
    pub fn set_editor_placeholder(
        &mut self,
        id: NodeId,
        text: impl Into<String>,
    ) -> Result<bool, UiError> {
        self.node(id)?;
        let editor = self
            .interaction
            .editors
            .get_mut(id.slot)
            .ok_or_else(|| UiError::View("node is not an editable field".into()))?;
        let text = text.into();
        let line = text
            .split([
                '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
            ])
            .next()
            .filter(|line| !line.is_empty());
        if editor.placeholder.as_deref() == line {
            return Ok(false);
        }
        editor.placeholder = line.map(Rc::from);
        self.dirty_editor(id);
        Ok(true)
    }

    pub(in crate::ui) fn repaint_visible_placeholders(&mut self) -> bool {
        let dirty: Vec<_> = self
            .interaction
            .editors
            .iter()
            .filter_map(|(_, editor)| {
                editor.placeholder.as_ref()?;
                if let Ok(model) = editor.control.model()
                    && editor.visible_placeholder(&model).is_none()
                {
                    return None;
                }
                editor.control.node()
            })
            .collect();
        let changed = !dirty.is_empty();
        for id in dirty {
            self.dirty_editor(id);
        }
        changed
    }
}

impl EditorNode {
    pub(super) fn visible_placeholder(&self, model: &Editor) -> Option<&Rc<str>> {
        self.placeholder
            .as_ref()
            .filter(|_| model.source().is_empty() && model.presentation().text.is_empty())
    }
}
