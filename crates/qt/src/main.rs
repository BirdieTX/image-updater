mod updater;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQuickStyle, QString, QUrl};

fn main() {
    let mut app = QGuiApplication::new();

    if let Some(mut app) = app.as_mut() {
        app.as_mut().set_application_name(&QString::from("image-updater-qt"));
        app.as_mut().set_application_display_name(&QString::from("System Updates"));
        app.as_mut().set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
    }
    // Lets the desktop match the window to the .desktop file (icon, name).
    QGuiApplication::set_desktop_file_name(&QString::from(&format!(
        "{}.Qt",
        image_updater_core::APP_ID
    )));
    // KDE Plasma sets its own style. Other desktops get Fusion.
    QQuickStyle::set_fallback_style(&QString::from("Fusion"));

    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from(
            "qrc:/qt/qml/io/github/birdietx/ImageUpdater/qml/main.qml",
        ));
    }

    if let Some(app) = app.as_mut() {
        std::process::exit(app.exec());
    }
}
