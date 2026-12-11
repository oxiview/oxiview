//! Strongly-typed retained node semantics for native accessibility projection.

use super::{
    NodeId, UiCommandSender, UiCommands, UiError, UiTree, View,
    commands::{Command, Work},
    reactive_error,
};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_style::InteractionState;

/// Canonical semantic role of a retained UI node.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum SemanticRole {
    /// Generic container or presentation box with no specialized role.
    #[default]
    Generic,
    /// Top-level window surface.
    Window,
    /// Logical group of related controls.
    Group,
    /// Toolbar strip of action controls.
    Toolbar,
    /// Named landmark region.
    Region,
    /// Readable document content surface.
    Document,
    /// Section heading.
    Heading,
    /// Static text label or caption.
    Label,
    /// Interactive navigation link.
    Link,
    /// Graphic, icon, or illustration.
    Image,
    /// Push button activated by click, Space, or Enter.
    Button,
    /// Two-state toggle button.
    ToggleButton,
    /// Discrete two-state or tri-state checkbox.
    Checkbox,
    /// On/off switch control.
    Switch,
    /// Mutually exclusive group of radio options.
    RadioGroup,
    /// Single mutually exclusive option inside a radio group.
    Radio,
    /// Editable plain or rich text input.
    TextBox,
    /// Editable search query field.
    SearchBox,
    /// Numeric stepper input.
    SpinButton,
    /// Continuous or stepped range slider.
    Slider,
    /// Determinate or indeterminate progress indicator.
    ProgressBar,
    /// Scrollbar track and thumb control.
    Scrollbar,
    /// Scrollable viewport container.
    ScrollArea,
    /// Sequential list container.
    List,
    /// Item inside a list.
    ListItem,
    /// Selectable listbox widget.
    ListBox,
    /// Selectable option inside a listbox or combobox.
    OptionItem,
    /// Composite input paired with a popup list.
    ComboBox,
    /// Two-dimensional data table or grid.
    Table,
    /// Header cell describing a table column.
    ColumnHeader,
    /// Header cell describing a table row.
    RowHeader,
    /// Row inside a table or treegrid.
    Row,
    /// Data cell inside a row.
    Cell,
    /// Hierarchical tree view.
    Tree,
    /// Expandable or leaf node inside a tree.
    TreeItem,
    /// Container of tab controls.
    TabList,
    /// Selectable tab header.
    Tab,
    /// Content panel associated with a tab.
    TabPanel,
    /// Action menu popup or bar.
    Menu,
    /// Command item inside a menu.
    MenuItem,
    /// Contextual tooltip overlay.
    Tooltip,
    /// Non-modal anchored popover surface.
    Popover,
    /// Modal or non-modal dialog surface.
    Dialog,
    /// Dialog requiring immediate acknowledgment.
    AlertDialog,
    /// Important validation or status alert message.
    Alert,
    /// Live status readout region.
    Status,
    /// Application-defined custom role token.
    Custom(String),
}

impl SemanticRole {
    /// Returns the lowercase canonical role identifier.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Generic => "generic",
            Self::Window => "window",
            Self::Group => "group",
            Self::Toolbar => "toolbar",
            Self::Region => "region",
            Self::Document => "document",
            Self::Heading => "heading",
            Self::Label => "label",
            Self::Link => "link",
            Self::Image => "image",
            Self::Button => "button",
            Self::ToggleButton => "togglebutton",
            Self::Checkbox => "checkbox",
            Self::Switch => "switch",
            Self::RadioGroup => "radiogroup",
            Self::Radio => "radio",
            Self::TextBox => "textbox",
            Self::SearchBox => "searchbox",
            Self::SpinButton => "spinbutton",
            Self::Slider => "slider",
            Self::ProgressBar => "progressbar",
            Self::Scrollbar => "scrollbar",
            Self::ScrollArea => "scrollarea",
            Self::List => "list",
            Self::ListItem => "listitem",
            Self::ListBox => "listbox",
            Self::OptionItem => "option",
            Self::ComboBox => "combobox",
            Self::Table => "table",
            Self::ColumnHeader => "columnheader",
            Self::RowHeader => "rowheader",
            Self::Row => "row",
            Self::Cell => "cell",
            Self::Tree => "tree",
            Self::TreeItem => "treeitem",
            Self::TabList => "tablist",
            Self::Tab => "tab",
            Self::TabPanel => "tabpanel",
            Self::Menu => "menu",
            Self::MenuItem => "menuitem",
            Self::Tooltip => "tooltip",
            Self::Popover => "popover",
            Self::Dialog => "dialog",
            Self::AlertDialog => "alertdialog",
            Self::Alert => "alert",
            Self::Status => "status",
            Self::Custom(role) => role.as_str(),
        }
    }
}

/// Checked state for checkboxes, switches, toggle buttons, and radio controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckedState {
    /// Control is off or unchecked.
    Unchecked,
    /// Control is on or checked.
    Checked,
    /// Control represents a partially selected group.
    Mixed,
}

impl CheckedState {
    /// Whether this state is [`Self::Checked`].
    pub const fn is_checked(self) -> bool {
        matches!(self, Self::Checked)
    }
}

impl From<bool> for CheckedState {
    fn from(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

/// Structured numeric value and optional range bounds for sliders, scrollbars, and progress bars.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct NumericSemantics {
    /// Current numeric position or value.
    pub value: f64,
    /// Inclusive minimum bound, if bounded.
    pub min: Option<f64>,
    /// Inclusive maximum bound, if bounded.
    pub max: Option<f64>,
}

impl NumericSemantics {
    /// Creates unbounded numeric semantics for `value`.
    pub const fn new(value: f64) -> Self {
        Self {
            value,
            min: None,
            max: None,
        }
    }

    /// Attaches inclusive `min` and `max` bounds.
    pub const fn range(mut self, min: f64, max: f64) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }
}

/// Optional retained semantics with Action names contributed by registrations.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct NodeSemantics {
    /// Typed semantic role.
    pub role: SemanticRole,
    /// Human-readable accessible name or label.
    pub label: String,
    /// Current human-readable semantic value.
    pub value: String,
    /// Checked state for toggleable or selectable controls.
    pub checked: Option<CheckedState>,
    /// Selection state for list, tab, radio, or tree items.
    pub selected: Option<bool>,
    /// Expansion state for disclosures, popovers, comboboxes, or tree items.
    pub expanded: Option<bool>,
    /// Whether the control or region is busy performing asynchronous work.
    pub busy: bool,
    /// Whether the control's current value failed validation.
    pub invalid: bool,
    /// Whether the control allows focus and text selection without modifying its value.
    pub read_only: bool,
    /// Structured numeric position and range bounds.
    pub numeric: Option<NumericSemantics>,
    /// Identifiers of supported actions, synchronized from node registrations.
    pub actions: Vec<String>,
}

impl NodeSemantics {
    /// Creates semantics with a typed role and accessible label.
    pub fn new(role: SemanticRole, label: impl Into<String>) -> Self {
        Self {
            role,
            label: label.into(),
            ..Self::default()
        }
    }

    /// Sets the human-readable semantic value.
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    /// Sets the checked state.
    pub fn with_checked(mut self, checked: CheckedState) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Sets the item selection state.
    pub fn with_selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Sets the disclosure or tree-item expansion state.
    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Marks whether the node is busy.
    pub fn with_busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Marks whether the node's value is invalid.
    pub fn with_invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Marks whether the node is read-only.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Attaches structured numeric value and optional range bounds.
    pub fn with_numeric(mut self, numeric: NumericSemantics) -> Self {
        self.numeric = Some(numeric);
        self
    }
}

impl View {
    /// Binds semantic metadata to signals read by `compute` while preserving registered Actions.
    pub fn bind_semantics(
        mut self,
        mut compute: impl FnMut() -> Result<Option<NodeSemantics>, ReactiveError> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(move |id, sender| {
            effect(move || {
                sender
                    .set_semantics(id, compute()?)
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map_err(reactive_error)?;
            Ok(())
        }));
        self
    }
}

impl UiTree {
    /// Replaces the node's semantics and refreshes selectors affected by its new state.
    ///
    /// # Errors
    /// Returns an error if the node is unavailable or its interaction update fails.
    pub fn set_semantics(
        &mut self,
        id: NodeId,
        semantics: Option<NodeSemantics>,
    ) -> Result<(), UiError> {
        let changed = self.replace_semantics(id, semantics)?;
        self.settle_semantic_styles(changed)
    }

    /// Sets the semantic checked state. Both checked and mixed match the checked selector.
    ///
    /// # Errors
    /// Returns an error if the node is unavailable or its interaction update fails.
    pub fn set_checked(
        &mut self,
        id: NodeId,
        checked: impl Into<CheckedState>,
    ) -> Result<(), UiError> {
        self.edit_semantic_state(id, |semantics| semantics.checked = Some(checked.into()))
    }

    /// Sets the node's semantic selection and its selected selector.
    ///
    /// # Errors
    /// Returns an error if the node is unavailable or its interaction update fails.
    pub fn set_selected(&mut self, id: NodeId, selected: bool) -> Result<(), UiError> {
        self.edit_semantic_state(id, |semantics| semantics.selected = Some(selected))
    }

    /// Sets the node's semantic validation state and its invalid selector.
    ///
    /// # Errors
    /// Returns an error if the node is unavailable or its interaction update fails.
    pub fn set_invalid(&mut self, id: NodeId, invalid: bool) -> Result<(), UiError> {
        self.edit_semantic_state(id, |semantics| semantics.invalid = invalid)
    }

    /// Reads retained semantic data and the node's supported Action names.
    pub fn semantics(&self, id: NodeId) -> Result<Option<&NodeSemantics>, UiError> {
        self.node(id)?;
        Ok(self.arena.semantics.get(id.slot))
    }

    pub(super) fn semantic_interaction_state(&self, id: NodeId) -> InteractionState {
        let Some(semantics) = self.arena.semantics.get(id.slot) else {
            return InteractionState::default();
        };
        InteractionState {
            checked: matches!(
                semantics.checked,
                Some(CheckedState::Checked | CheckedState::Mixed)
            ),
            selected: semantics.selected == Some(true),
            invalid: semantics.invalid,
            ..InteractionState::default()
        }
    }

    fn replace_semantics(
        &mut self,
        id: NodeId,
        semantics: Option<NodeSemantics>,
    ) -> Result<bool, UiError> {
        self.node(id)?;
        let previous = self.semantic_interaction_state(id);
        if let Some(semantics) = semantics {
            self.arena.semantics.insert(id.slot, semantics);
        } else {
            self.arena.semantics.remove(id.slot);
        }
        self.sync_action_semantics(id)?;
        self.publish_semantic_change(id, previous)
    }

    fn edit_semantic_state(
        &mut self,
        id: NodeId,
        edit: impl FnOnce(&mut NodeSemantics),
    ) -> Result<(), UiError> {
        self.node(id)?;
        let previous = self.semantic_interaction_state(id);
        edit(
            self.arena
                .semantics
                .get_or_insert_with(id.slot, NodeSemantics::default)?,
        );
        let changed = self.publish_semantic_change(id, previous)?;
        self.settle_semantic_styles(changed)
    }

    fn publish_semantic_change(
        &mut self,
        id: NodeId,
        previous: InteractionState,
    ) -> Result<bool, UiError> {
        if self.semantic_interaction_state(id) == previous {
            return Ok(false);
        }
        self.publish_node_states([id])?;
        Ok(true)
    }

    fn settle_semantic_styles(&mut self, changed: bool) -> Result<(), UiError> {
        if changed && self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(&mut |_, _, _| {}, &mut Work::default())?;
            self.publish_pointer_cursor();
        }
        Ok(())
    }
}

impl UiCommands {
    /// Queues replacement of optional semantic metadata while preserving registered Actions.
    pub fn set_semantics(&mut self, id: NodeId, semantics: Option<NodeSemantics>) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.replace_semantics(id, semantics).map(|_| ())),
        ));
    }
}

impl UiCommandSender {
    /// Queues replacement of optional semantic metadata while preserving registered Actions.
    pub fn set_semantics(
        &self,
        node: NodeId,
        semantics: Option<NodeSemantics>,
    ) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.replace_semantics(node, semantics).map(|_| ())),
        )
    }
}
