use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("io.github.birdietx.ImageUpdater").qml_files(["qml/main.qml"]),
    )
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .qrc("icons.qrc")
        .files(["src/updater.rs"])
        .build();
}
