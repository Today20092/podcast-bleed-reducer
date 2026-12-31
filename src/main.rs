#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> iced::Result {
    rust_app::support::install();
    if let Some(code) = rust_app::support::cli() {
        std::process::exit(code);
    }
    if let Some(code) = rust_app::updater::cli() {
        std::process::exit(code);
    }
    let args: Vec<_> = std::env::args_os().collect();
    #[cfg(all(feature = "updater-test-key", debug_assertions))]
    if args.iter().any(|a| a == "--update-health")
        && std::env::var("CLEANSLATE_UPDATE_FIXTURE_FAILURE").as_deref() == Ok("gui-crash")
    {
        std::process::exit(74);
    }
    if args.iter().any(|arg| arg == "--package-self-check") {
        #[cfg(all(feature = "updater-test-key", debug_assertions))]
        if std::env::var("CLEANSLATE_UPDATE_FIXTURE_FAILURE").as_deref() == Ok("self-check") {
            std::process::exit(75);
        }
        let report_path = args
            .iter()
            .position(|arg| arg == "--report")
            .map(|index| args.get(index + 1));
        if report_path == Some(None) {
            eprintln!("--report requires a path");
            std::process::exit(2);
        }
        let report = report_path.flatten().map(std::path::Path::new);
        let passed = rust_app::report_package_self_check(report);
        std::process::exit(if passed { 0 } else { 1 });
    }
    let _installation = match rust_app::updater::InstallationLock::startup() {
        Ok(lock) => lock,
        Err(error) => {
            rust_app::support::record_fatal("startup", &error);
            rfd::MessageDialog::new()
                .set_title("CleanSlate recovery")
                .set_description(&error)
                .set_level(rfd::MessageLevel::Error)
                .show();
            return Ok(());
        }
    };
    // Iced has no crash-recovery dialog; Blood shows it. The marker still tracks clean exits.
    let _recovery = rust_app::support::begin_run();
    rust_app::app::run()
}
