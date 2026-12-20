fn main() {
    // Builds the app's own icons into the program, so the app does not
    // depend on the icon theme (Adwaita, Breeze and others).
    glib_build_tools::compile_resources(
        &["../../data/icons"],
        "icons.gresource.xml",
        "icons.gresource",
    );
}
