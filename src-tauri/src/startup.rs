use std::{
    fmt::Display,
    sync::atomic::{AtomicBool, Ordering},
};

static STARTING: AtomicBool = AtomicBool::new(true);
pub type Result<T> = std::result::Result<T, Error>;

pub struct Error {
    stage: &'static str,
    detail: String,
    hint: Option<&'static str>,
}

impl Error {
    pub fn new(stage: &'static str, detail: impl Display) -> Self {
        Self {
            stage,
            detail: detail.to_string(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }
}

pub fn step<T>(stage: &'static str, result: std::result::Result<T, impl Display>) -> Result<T> {
    result.map_err(|error| Error::new(stage, error))
}

pub fn ready() {
    STARTING.store(false, Ordering::Relaxed);
}

pub fn install_panic_hook() {
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if STARTING.swap(false, Ordering::Relaxed) {
            show(Error::new("Непредвиденный сбой при запуске", info));
        }
        original(info);
    }));
}

pub fn terminate(error: Error) -> ! {
    ready();
    show(error);
    std::process::exit(1)
}

fn show(error: Error) {
    let mut description = format!(
        "Версия {}\nЭтап: {}\n\n{}",
        env!("CARGO_PKG_VERSION"),
        error.stage,
        error.detail
    );
    if let Some(hint) = error.hint {
        description.push_str("\n\n");
        description.push_str(hint);
    }
    description.push_str("\n\nНажмите Ctrl+C, чтобы скопировать сообщение.");
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Stalker Journal — ошибка запуска")
        .set_description(description)
        .show();
}
