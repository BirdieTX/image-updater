//! The `Updater` QML object. It holds the state that main.qml shows.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, window_title)]
        #[qproperty(QString, icon_name)]
        #[qproperty(QString, status_title)]
        #[qproperty(QString, status_description)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, progress_indeterminate)]
        #[qproperty(f64, progress_fraction)]
        #[qproperty(QString, progress_text)]
        #[qproperty(bool, restart_visible)]
        #[qproperty(QString, live_text)]
        type Updater = super::UpdaterRust;

        /// Starts an update check.
        #[qinvokable]
        fn check(self: Pin<&mut Self>);

        /// Opens the restart dialog of the desktop.
        #[qinvokable]
        fn restart(self: &Self);

        /// One line of helper output, for the Details area.
        #[qsignal]
        fn output_line(self: Pin<&mut Self>, line: QString);
    }

    impl cxx_qt::Threading for Updater {}
}

use std::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use image_updater_core::{self as iu, Config, Outcome};

pub struct UpdaterRust {
    window_title: QString,
    icon_name: QString,
    status_title: QString,
    status_description: QString,
    busy: bool,
    progress_indeterminate: bool,
    progress_fraction: f64,
    progress_text: QString,
    restart_visible: bool,
    live_text: QString,
    config: Config,
}

impl Default for UpdaterRust {
    fn default() -> Self {
        let config = Config::load();
        Self {
            window_title: QString::from(&iu::window_title(&config)),
            icon_name: icon(iu::ICON_UPDATE),
            status_title: QString::from("System updates"),
            status_description: QString::from("Click the button to check for updates."),
            busy: false,
            progress_indeterminate: true,
            progress_fraction: 0.0,
            progress_text: QString::default(),
            restart_visible: false,
            live_text: QString::default(),
            config,
        }
    }
}

/// Qt icon themes use names without "-symbolic" more often.
fn icon(name: &str) -> QString {
    QString::from(&format!("qrc:/icons/{name}.svg"))
}

impl qobject::Updater {
    pub fn check(mut self: Pin<&mut Self>) {
        if *self.busy() {
            return;
        }
        self.as_mut().set_busy(true);
        self.as_mut().set_restart_visible(false);
        self.as_mut().set_icon_name(icon(iu::ICON_UPDATE));
        self.as_mut().set_status_title(QString::from("Checking for updates…"));
        self.as_mut().set_status_description(QString::from(
            "This may take a while, you can continue using your computer.",
        ));
        self.as_mut().set_progress_indeterminate(true);
        self.as_mut().set_progress_fraction(0.0);
        self.as_mut().set_progress_text(QString::from("Checking for updates…"));

        let config = self.rust().config.clone();
        for warning in &config.warnings {
            self.as_mut().output_line(QString::from(&format!("Settings: {warning}")));
        }
        let backend = config.resolve_backend();
        self.as_mut()
            .output_line(QString::from(&format!("Update tool: {}\n", backend.as_str())));

        let argv = iu::helper_argv(backend);
        let qt_thread = self.qt_thread();

        std::thread::spawn(move || {
            let mut result: Option<Outcome> = None;
            let exit = iu::run_blocking(&argv, |line| {
                if let Some(outcome) = iu::parse_result(line) {
                    result = Some(outcome);
                    return;
                }
                if let Some(live) = iu::parse_live(line) {
                    let text = live.join("\n");
                    // The live lines can also hold progress (for example "layers needed").
                    let progress = live.iter().rev().find_map(|l| iu::parse_progress(l));
                    qt_thread
                        .queue(move |mut obj| {
                            obj.as_mut().set_live_text(QString::from(&text));
                            if let Some(p) = progress {
                                obj.as_mut().set_progress_text(QString::from(&p.label()));
                                match p.fraction() {
                                    Some(f) => {
                                        obj.as_mut().set_progress_indeterminate(false);
                                        obj.as_mut().set_progress_fraction(f);
                                    }
                                    None => obj.as_mut().set_progress_indeterminate(true),
                                }
                            }
                        })
                        .ok();
                    return;
                }
                let line = line.to_string();
                let progress = iu::parse_progress(&line);
                // `.ok()`: the window may be closed while the helper runs.
                qt_thread
                    .queue(move |mut obj| {
                        obj.as_mut().output_line(QString::from(&line));
                        if let Some(p) = progress {
                            obj.as_mut().set_progress_text(QString::from(&p.label()));
                            match p.fraction() {
                                Some(f) => {
                                    obj.as_mut().set_progress_indeterminate(false);
                                    obj.as_mut().set_progress_fraction(f);
                                }
                                None => obj.as_mut().set_progress_indeterminate(true),
                            }
                        }
                    })
                    .ok();
            });

            let outcome = match (result, exit) {
                (Some(o), _) => o,
                (None, Ok(code)) => iu::outcome_from_exit(code),
                (None, Err(e)) => Outcome::Failed(e),
            };
            qt_thread
                .queue(move |mut obj| {
                    obj.as_mut().set_icon_name(icon(outcome.icon()));
                    obj.as_mut().set_status_title(QString::from(outcome.title()));
                    obj.as_mut().set_status_description(QString::from(&outcome.description()));
                    obj.as_mut().set_restart_visible(matches!(outcome, Outcome::Staged));
                    obj.as_mut().set_busy(false);
                })
                .ok();
        });
    }

    pub fn restart(&self) {
        let argv = iu::reboot_argv();
        if let Err(e) = std::process::Command::new(&argv[0]).args(&argv[1..]).spawn() {
            eprintln!("Could not start the restart command: {e}");
        }
    }
}
