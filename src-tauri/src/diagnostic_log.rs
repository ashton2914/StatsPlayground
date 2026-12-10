use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
static LOG_WRITE: Mutex<()> = Mutex::new(());

pub(crate) struct OperationLog {
    directory: Option<PathBuf>,
    component: &'static str,
    operation: &'static str,
    connector: &'static str,
    id: String,
    started: Instant,
}

/// Failure metadata is built from static labels and typed error codes only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FailureDetail {
    stage: &'static str,
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    sqlstate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    driver_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    os_error: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    io_kind: Option<String>,
}

impl FailureDetail {
    pub(crate) fn at(stage: &'static str, reason: &'static str) -> Self {
        Self {
            stage,
            reason,
            sqlstate: None,
            driver_code: None,
            os_error: None,
            io_kind: None,
        }
    }

    pub(crate) fn with_sqlstate(mut self, code: &str) -> Self {
        if code.len() == 5
            && code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            self.sqlstate = Some(code.into());
        }
        self
    }

    pub(crate) fn with_driver_code(mut self, code: i32) -> Self {
        self.driver_code = Some(code);
        self
    }

    pub(crate) fn with_io_kind(mut self, kind: io::ErrorKind) -> Self {
        self.io_kind = Some(format!("{kind:?}"));
        self
    }

    pub(crate) fn with_io_source(self, error: &(dyn std::error::Error + 'static)) -> Self {
        let mut cause = Some(error);
        while let Some(error) = cause {
            if let Some(io_error) = error.downcast_ref::<io::Error>() {
                return self.with_io(io_error);
            }
            cause = error.source();
        }
        self
    }

    pub(crate) fn with_io(mut self, error: &io::Error) -> Self {
        self.os_error = error.raw_os_error();
        self.with_io_kind(error.kind())
    }
}

pub(crate) struct Failure {
    pub(crate) category: &'static str,
    pub(crate) detail: Option<FailureDetail>,
}

#[derive(Serialize)]
struct Entry<'a> {
    timestamp_unix_ms: u128,
    platform: &'static str,
    app_version: &'static str,
    component: &'static str,
    operation: &'static str,
    connector: &'static str,
    operation_id: &'a str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    elapsed_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_category: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<FailureDetail>,
}

impl OperationLog {
    pub(crate) fn start(
        component: &'static str,
        operation: &'static str,
        connector: &'static str,
    ) -> Self {
        let home = if std::env::var("STATSPLAYGROUND_LOG").as_deref() == Ok("off") {
            None
        } else {
            std::env::home_dir().filter(|path| path.is_absolute())
        };
        Self::begin(home.as_deref(), component, operation, connector)
    }

    #[cfg(test)]
    pub(crate) fn start_in(
        home: &Path,
        component: &'static str,
        operation: &'static str,
        connector: &'static str,
    ) -> Self {
        Self::begin(Some(home), component, operation, connector)
    }

    fn begin(
        home: Option<&Path>,
        component: &'static str,
        operation: &'static str,
        connector: &'static str,
    ) -> Self {
        let log = Self {
            directory: home.map(|path| path.join(".statsplayground")),
            component,
            operation,
            connector,
            id: uuid::Uuid::new_v4().to_string(),
            started: Instant::now(),
        };
        log.write("started", None, None);
        log
    }

    pub(crate) fn set_connector(&mut self, connector: &'static str) {
        self.connector = connector;
    }

    pub(crate) fn finish(self, failure: Option<Failure>) {
        let status = match failure.as_ref().map(|failure| failure.category) {
            None => "completed",
            Some("cancelled") => "cancelled",
            Some(_) => "failed",
        };
        self.write(status, Some(self.started.elapsed().as_millis()), failure);
    }

    fn write(&self, status: &'static str, elapsed_ms: Option<u128>, failure: Option<Failure>) {
        let Some(directory) = &self.directory else {
            return;
        };
        let entry = Entry {
            timestamp_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
            platform: std::env::consts::OS,
            app_version: env!("CARGO_PKG_VERSION"),
            component: self.component,
            operation: self.operation,
            connector: self.connector,
            operation_id: &self.id,
            status,
            elapsed_ms,
            error_category: failure.as_ref().map(|failure| failure.category),
            failure: failure.map(|failure| {
                failure
                    .detail
                    .unwrap_or_else(|| FailureDetail::at(self.operation, failure.category))
            }),
        };
        // Diagnostics are best effort and must never replace the operation's result.
        if let Ok(mut line) = serde_json::to_vec(&entry) {
            line.push(b'\n');
            let _ = append(directory, self.component, &line);
        }
    }
}

fn append(directory: &Path, component: &str, line: &[u8]) -> io::Result<()> {
    let _guard = LOG_WRITE
        .lock()
        .map_err(|_| io::Error::other("diagnostic log lock poisoned"))?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(directory) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(directory)?.is_dir() {
                return Err(error);
            }
        }
        Err(error) => return Err(error),
    }

    // Lock a separate file that stays in place when the active log is rotated.
    let lock_file = private_file_options()
        .write(true)
        .create(true)
        .open(directory.join(format!(".{component}.lock")))?;
    if !lock_file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid log lock file",
        ));
    }
    // A suspended process holding the lock must not block DataLink operations.
    lock_file.try_lock().map_err(io::Error::other)?;

    let path = directory.join(format!("{component}.log"));
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid log file",
            ));
        }
        Ok(metadata) if metadata.len().saturating_add(line.len() as u64) > MAX_LOG_BYTES => {
            fs::rename(&path, directory.join(format!("{component}.previous.log")))?;
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    private_file_options()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line)
}

fn private_file_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(
            (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_a_full_log_and_replaces_the_previous_archive() {
        let home = tempfile::tempdir().expect("temporary home");
        let directory = home.path().join(".statsplayground");
        append(&directory, "datalink", b"first\n").expect("create log");
        let path = directory.join("datalink.log");
        let archive = directory.join("datalink.previous.log");
        fs::write(&archive, "older entry").expect("existing archive");
        OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("open log")
            .set_len(MAX_LOG_BYTES)
            .expect("fill log");

        append(&directory, "datalink", b"next\n").expect("rotate log");

        assert_eq!(fs::read(&path).expect("active log"), b"next\n");
        assert_eq!(fs::metadata(archive).expect("archive").len(), MAX_LOG_BYTES);
    }

    #[test]
    fn an_unavailable_log_directory_does_not_interrupt_the_operation() {
        let home = tempfile::tempdir().expect("temporary home");
        let path = home.path().join(".statsplayground");
        fs::write(&path, "existing file").expect("occupy log directory");
        let log = OperationLog::start_in(home.path(), "datalink", "preview", "sqlite");

        log.finish(None);

        assert_eq!(
            fs::read_to_string(path).expect("original file"),
            "existing file"
        );
    }
}
