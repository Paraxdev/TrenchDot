//! `trenchdot.log`, what a user attaches to a bug report. Release builds on Windows have no console, so without it a
//! panic, a failed start or a driver crash would vanish. Each start moves the last log to `trenchdot.previous.log`.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

pub const FILE: &str = "trenchdot.log";
pub const PREVIOUS: &str = "trenchdot.previous.log";
const MAX_LINES: usize = 5000;

static OUT: Mutex<Option<File>> = Mutex::new(None);
static STARTED: OnceLock<Instant> = OnceLock::new();
static LINES: AtomicUsize = AtomicUsize::new(0);

/// Starts a fresh log in `dir` and routes the `log` records of wgpu, winit and eframe into it.
pub fn start(dir: &Path, header: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let _ = std::fs::rename(dir.join(FILE), dir.join(PREVIOUS));
    let mut file = File::create(dir.join(FILE))?;
    writeln!(file, "{header}")?;
    STARTED.get_or_init(Instant::now);
    *out() = Some(file);
    if log::set_logger(&Logger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }

    #[cfg(windows)]
    native::catch_crashes();
    Ok(())
}

/// Appends a line with the seconds since start. The file is unbuffered, so what was written survives a hard crash.
pub fn line(text: &str) {
    write_to(&mut out(), text);
}

fn out() -> MutexGuard<'static, Option<File>> {
    OUT.lock().unwrap_or_else(|e| e.into_inner())
}

fn write_to(out: &mut Option<File>, text: &str) {
    let Some(file) = out else { return };
    let n = LINES.fetch_add(1, Ordering::Relaxed);
    if n > MAX_LINES {
        return;
    }

    let secs = STARTED.get().map_or(0.0, |t| t.elapsed().as_secs_f64());
    let _ = if n == MAX_LINES { writeln!(file, "[{secs:9.3}] log is full, later lines are dropped") } else { writeln!(file, "[{secs:9.3}] {text}") };
}

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::Level::Warn || (meta.level() <= log::Level::Info && meta.target().starts_with("wgpu_core::instance"))
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            line(&format!("{} {}: {}", record.level(), record.target(), record.args()));
        }
    }

    fn flush(&self) {}
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
    };

    pub fn catch_crashes() {
        // SAFETY: installs a plain function pointer.
        unsafe { SetUnhandledExceptionFilter(Some(on_crash)) };
    }

    /// Names the module that crashed, which tells a driver crash (nvoglv64.dll, amdxx64.dll) from one of ours. Windows
    /// still shows its own report afterwards, since the filter passes the exception on.
    unsafe extern "system" fn on_crash(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows hands the filter a valid record for the faulting thread.
        let (code, address) = unsafe {
            let record = &*(*info).ExceptionRecord;
            (record.ExceptionCode as u32, record.ExceptionAddress)
        };

        let mut module: HMODULE = std::ptr::null_mut();
        let mut name = [0u16; 260];
        // SAFETY: the buffer outlives the calls and its length is passed along.
        let len = unsafe {
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, address as *const u16, &mut module) != 0 {
                GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32)
            } else {
                0
            }
        };

        // A module handle is the address it is loaded at, so the offset matches the dll whatever its load address.
        let offset = (address as usize).wrapping_sub(module as usize);
        let module = if len == 0 { "an unknown module".to_string() } else { String::from_utf16_lossy(&name[..len as usize]) };
        // try_lock, since the crashing thread may hold the lock and waiting on it would hang instead of closing.
        if let Ok(mut out) = super::OUT.try_lock() {
            super::write_to(&mut out, &format!("TrenchDot crashed with exception {code:#010x} in {module} at offset {offset:#x}"));
        }

        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_keeps_the_last_log_as_previous() {
        let dir = tempfile::tempdir().unwrap();
        start(dir.path(), "first run").unwrap();
        line("opening the window");
        start(dir.path(), "second run").unwrap();
        line("window ready");
        *out() = None;
        let previous = std::fs::read_to_string(dir.path().join(PREVIOUS)).unwrap();
        let current = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(previous.starts_with("first run\n") && previous.contains("] opening the window\n"), "{previous}");
        assert!(current.starts_with("second run\n") && current.contains("] window ready\n") && !current.contains("opening"), "{current}");
    }
}
