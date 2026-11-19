//! Verify that compiled file views resolve names in a facade consumer.
#![cfg(feature = "unstable-desktop")]

mod templates {
    oxiview::oxi_module!("tests/named.oxi");
}

#[test]
fn file_fragment_captures_the_callers_local_style() -> Result<(), oxiview::core::UiError> {
    let mut tree = oxiview::core::UiTree::new()?;
    let root = tree.root();
    let style = templates::appearance(0.75);
    let fragment = oxiview::oxi_view!("tests/captured.oxi");
    for view in [
        fragment,
        templates::panel(0.75),
        oxiview::view! { <Node style={templates::appearance(0.75)}/> },
    ] {
        let id = tree.mount(root, view)?;
        assert_eq!(tree.style(id)?.opacity, 0.75);
    }
    Ok(())
}
