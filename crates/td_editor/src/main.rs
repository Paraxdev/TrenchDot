// Release builds open no console window on Windows, see attach_console for terminal runs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    #[cfg(all(windows, not(debug_assertions)))]
    attach_console();
    let args = td_editor::CliArgs::parse(std::env::args().skip(1));
    if args.help {
        print!("{}", td_editor::USAGE);
        return Ok(());
    }

    if !args.errors.is_empty() {
        for e in &args.errors {
            eprintln!("trenchdot: {e}");
        }

        eprintln!("Run trenchdot --help to list the options.");
        std::process::exit(2);
    }

    if let Some(c) = &args.convert {
        if let Err(e) = td_editor::convert(c) {
            eprintln!("{e}");
            std::process::exit(1);
        }

        return Ok(());
    }

    td_editor::run(args)
}

/// A windows subsystem exe gets no console, so `--help` and `--dump` print into the terminal that started it. Pipes a
/// parent hands over, as an MCP client does, are kept.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
    // SAFETY: plain Win32 calls without pointer arguments.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() && GetStdHandle(STD_ERROR_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
