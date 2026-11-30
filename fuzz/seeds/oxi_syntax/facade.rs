mod panel {
    oxi_module!(crate = ::oxiview; "widgets.oxi");
    fn panel() {
        oxi_view!("plain.oxi");
        oxi_view!(crate = ::oxiview; r"中文/👩‍💻.oxi");
    }
}
