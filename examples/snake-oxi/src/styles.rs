//! Visual state for the game buttons' pressed faces.

oxiview_macros::oxi_module!("src/styles.oxi");

#[derive(Clone, Copy)]
pub(crate) enum ButtonPress {
    Resting,
    Primary,
    Secondary,
}

impl ButtonPress {
    pub(crate) fn new(pressed: bool, primary: bool) -> Self {
        match (pressed, primary) {
            (false, _) => Self::Resting,
            (true, true) => Self::Primary,
            (true, false) => Self::Secondary,
        }
    }
}
