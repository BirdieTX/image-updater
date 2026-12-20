use adw::prelude::*;
use gtk::{gio, glib};
use image_updater_core::{self as core, Config, Outcome};
use std::cell::Cell;
use std::ffi::OsStr;
use std::rc::Rc;
use std::time::Duration;

fn icon(name: &str) -> String {
    format!("{}-{name}-symbolic", core::APP_ID)
}

fn main() -> glib::ExitCode {
    gio::resources_register_include!("icons.gresource").expect("icons are built in");

    let app = adw::Application::builder().application_id(core::APP_ID).build();
    app.connect_startup(|_| {
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display)
                .add_resource_path("/io/github/birdietx/ImageUpdater/icons");
        }
    });
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    // Only one window. A second start shows the first window.
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let config = Rc::new(Config::load());

    // Status page: large icon, title and description.
    let status = adw::StatusPage::builder()
        .icon_name(icon(core::ICON_UPDATE))
        .title(core::os_pretty_name().unwrap_or_default())
        .vexpand(true)
        .build();

    let progress = gtk::ProgressBar::builder()
        .show_text(true)
        .width_request(300)
        .halign(gtk::Align::Center)
        .visible(false)
        .build();

    let button = gtk::Button::builder()
        .label("Check for updates")
        .halign(gtk::Align::Center)
        .build();
    button.add_css_class("pill");

    let restart_button = gtk::Button::builder()
        .label("Restart now")
        .halign(gtk::Align::Center)
        .visible(false)
        .build();
    restart_button.add_css_class("suggested-action");
    restart_button.add_css_class("pill");

    restart_button.connect_clicked(|_| {
        let argv = core::reboot_argv();
        let argv: Vec<&OsStr> = argv.iter().map(OsStr::new).collect();
        if let Err(e) = gio::Subprocess::newv(&argv, gio::SubprocessFlags::NONE) {
            eprintln!("Could not start the restart command: {e}");
        }
    });

    let buttons = gtk::Box::new(gtk::Orientation::Vertical, 12);
    buttons.append(&progress);
    buttons.append(&button);
    buttons.append(&restart_button);
    status.set_child(Some(&buttons));

    // Command output, in a section that is closed by default.
    let output = gtk::TextView::builder().editable(false).monospace(true).build();
    let scroll = gtk::ScrolledWindow::builder()
        .child(&output)
        .min_content_height(200)
        .build();
    let details = gtk::Expander::builder()
        .label("Details")
        .child(&scroll)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .build();

    button.connect_clicked(glib::clone!(
        #[weak] status,
        #[weak] progress,
        #[weak] output,
        #[weak] restart_button,
        #[strong] config,
        move |button| {
            button.set_sensitive(false);
            restart_button.set_visible(false);
            progress.set_visible(true);
            status.set_icon_name(Some(&icon(core::ICON_UPDATE)));
            status.set_title("Checking for updates…");
            status.set_description(Some(
                "This may take a while, you can continue using your computer.",
            ));

            glib::spawn_future_local(glib::clone!(
                #[weak] button,
                #[weak] status,
                #[weak] progress,
                #[weak] output,
                #[weak] restart_button,
                #[strong] config,
                async move {
                    let outcome = update_system(&config, &output, &progress).await;
                    status.set_icon_name(Some(&icon(outcome.icon())));
                    status.set_title(outcome.title());
                    status.set_description(Some(&outcome.description()));
                    restart_button.set_visible(matches!(outcome, Outcome::Staged));
                    progress.set_visible(false);
                    button.set_sensitive(true);
                }
            ));
        }
    ));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&adw::HeaderBar::new());
    content.append(&status);
    content.append(&details);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(core::window_title(&config))
        .default_width(600)
        .default_height(500)
        .content(&content)
        .build();
    window.present();
}

/// Starts the helper, shows its output and reads the result.
async fn update_system(config: &Config, output: &gtk::TextView, progress: &gtk::ProgressBar) -> Outcome {
    output.buffer().set_text("");
    for warning in &config.warnings {
        append(output, &format!("Settings: {warning}\n"));
    }
    let backend = config.resolve_backend();
    append(output, &format!("Update tool: {}\n\n", backend.as_str()));

    progress.set_fraction(0.0);
    progress.set_text(Some("Checking for updates…"));

    // The bar pulses while there is no layer count (checking and installing).
    let pulsing = Rc::new(Cell::new(true));
    let pulse_timer = glib::timeout_add_local(
        Duration::from_millis(150),
        glib::clone!(
            #[weak] progress,
            #[strong] pulsing,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if pulsing.get() {
                    progress.pulse();
                }
                glib::ControlFlow::Continue
            }
        ),
    );

    let mut result: Option<Outcome> = None;
    let argv = core::helper_argv(backend);
    let exit = run_command(output, &argv, |line| {
        if let Some(outcome) = core::parse_result(line) {
            result = Some(outcome);
            return;
        }
        
        if let Some(p) = core::parse_progress(line) {
            match p.fraction() {
                Some(f) => {
                    pulsing.set(false);
                    progress.set_fraction(f);
                }
                None => pulsing.set(true),
            }
            progress.set_text(Some(&p.label()));
        }
    })
    .await;

    pulse_timer.remove();

    match (result, exit) {
        (Some(outcome), _) => outcome,
        (None, Ok(code)) => core::outcome_from_exit(code),
        (None, Err(e)) => Outcome::Failed(e),
    }
}

/// Runs a command and shows its output live. Gives the exit code.
async fn run_command(
    output: &gtk::TextView,
    args: &[String],
    mut on_line: impl FnMut(&str),
) -> Result<i32, String> {
    let argv: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE;

    let process = gio::Subprocess::newv(&argv, flags).map_err(|e| {
        let message = format!("Could not start {}: {e}", args[0]);
        append(output, &format!("{message}\n"));
        message
    })?;

    let stdout = process.stdout_pipe().expect("stdout is piped");
    let reader = gio::DataInputStream::new(&stdout);
    loop {
        match reader.read_line_utf8_future(glib::Priority::DEFAULT).await {
            Ok(Some(line)) => {
                if let Some(live) = core::parse_live(&line) {
                    set_live(output, &live);
                    // The live lines can also hold progress (for example "layers needed").
                    live.iter().for_each(|l| on_line(l));
                } else {
                    if !core::is_protocol_line(&line) {
                        append(output, &format!("{line}\n"));
                    }
                    on_line(&line);
                }
            }
            Ok(None) => break,
            Err(e) => {
                append(output, &format!("Read error: {e}\n"));
                break;
            }
        }
    }

    process.wait_future().await.map_err(|e| e.to_string())?;
    Ok(if process.has_exited() { process.exit_status() } else { -1 })
}

/// The live area is the text from the "live" mark to the end of the buffer.
/// Normal lines go before it; set_live() replaces it.
fn live_mark(buffer: &gtk::TextBuffer) -> gtk::TextMark {
    buffer
        .mark("live")
        .unwrap_or_else(|| buffer.create_mark(Some("live"), &buffer.end_iter(), false))
}

fn append(output: &gtk::TextView, text: &str) {
    let buffer = output.buffer();
    let live = live_mark(&buffer);
    buffer.insert(&mut buffer.iter_at_mark(&live), text);
    scroll_to_end(output);
}

/// Replaces the live area (bootc) with new lines.
fn set_live(output: &gtk::TextView, lines: &[String]) {
    let buffer = output.buffer();
    let live = live_mark(&buffer);
    buffer.delete(&mut buffer.iter_at_mark(&live), &mut buffer.end_iter());
    let offset = buffer.end_iter().offset();
    buffer.insert(&mut buffer.end_iter(), &lines.join("\n"));
    // The mark moved with the inserted text: put it back before the live text.
    buffer.move_mark(&live, &buffer.iter_at_offset(offset));
    scroll_to_end(output);
}

fn scroll_to_end(output: &gtk::TextView) {
    let buffer = output.buffer();
    let mark = buffer
        .mark("end")
        .unwrap_or_else(|| buffer.create_mark(Some("end"), &buffer.end_iter(), false));
    // Start of the last line, so long lines do not scroll the view to the right.
    let mut last_line = buffer.end_iter();
    last_line.set_line_offset(0);
    buffer.move_mark(&mark, &last_line);
    output.scroll_to_mark(&mark, 0.0, false, 0.0, 1.0);
}