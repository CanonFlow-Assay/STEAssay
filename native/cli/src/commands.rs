use std::{
    ffi::OsString,
    io::{self, Read},
    path::Path,
    process::{ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use process_wrap::std::CommandWrap;
#[cfg(windows)]
use process_wrap::std::JobObject;
#[cfg(unix)]
use process_wrap::std::ProcessGroup;
use serde::Serialize;
use steassay_core::sha256;

const OUTPUT_LIMIT: usize = 1_048_576;
const DEADLINE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) enum Status {
    NotRun,
    Passed,
    Failed,
    Unavailable,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandReceipt {
    pub executable: String,
    pub arguments: Vec<String>,
    pub status: Status,
    pub exit_code: Option<i32>,
    pub output_digest: Option<String>,
}

impl CommandReceipt {
    pub fn collect(arguments: &[String], run: bool, root: &Path) -> Option<Self> {
        let (name, args) = arguments.split_first()?;
        let mut evidence = Self {
            executable: name.clone(),
            arguments: args.to_vec(),
            status: Status::NotRun,
            exit_code: None,
            output_digest: None,
        };
        if run {
            match execute(name, args, root) {
                Ok((status, digest)) => {
                    evidence.exit_code = status.code();
                    evidence.status = match status.code() {
                        Some(0) => Status::Passed,
                        Some(127) | None => Status::Unavailable,
                        Some(_) => Status::Failed,
                    };
                    evidence.output_digest = Some(digest);
                }
                Err(error) => {
                    evidence.status = Status::Unavailable;
                    evidence.output_digest = Some(sha256(error.to_string()));
                }
            }
        }
        Some(evidence)
    }
}

fn execute(name: &str, args: &[String], root: &Path) -> io::Result<(ExitStatus, String)> {
    let executable = executable_path(name, root)?;
    let mut command = CommandWrap::with_new(executable, |command| {
        command
            .args(args)
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    });
    #[cfg(unix)]
    command.wrap(ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(JobObject);
    let mut child = command.spawn()?;
    let expires = Instant::now() + DEADLINE;
    let capture = (|| {
        let stdout = child
            .stdout()
            .take()
            .ok_or_else(|| io::Error::other("Missing command stdout."))?;
        let stderr = child
            .stderr()
            .take()
            .ok_or_else(|| io::Error::other("Missing command stderr."))?;
        let bytes = Arc::new(AtomicUsize::new(0));
        let output = collect(stdout, Arc::clone(&bytes))?;
        let errors = collect(stderr, Arc::clone(&bytes))?;
        let status = loop {
            if Instant::now() >= expires || bytes.load(Ordering::Relaxed) > OUTPUT_LIMIT {
                return Err(io::Error::other(
                    "Required command exceeded its time or output limit.",
                ));
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            thread::sleep(Duration::from_millis(10));
        };
        // Close readers held by a descendant when the foreground command exits.
        let _ = child.kill();
        let stdout = output
            .recv_timeout(expires.saturating_duration_since(Instant::now()))
            .map_err(io::Error::other)??;
        let stderr = errors
            .recv_timeout(expires.saturating_duration_since(Instant::now()))
            .map_err(io::Error::other)??;
        let digest = sha256(format!(
            "stdout {}\nstderr {}\n",
            sha256(stdout),
            sha256(stderr)
        ));
        Ok((status, digest))
    })();
    if capture.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    capture
}

fn collect(
    source: impl Read + Send + 'static,
    bytes: Arc<AtomicUsize>,
) -> io::Result<mpsc::Receiver<io::Result<Vec<u8>>>> {
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("ste-command-output".into())
        .spawn(move || {
            let _ = send.send(read_output(source, &bytes));
        })?;
    Ok(receive)
}

fn read_output(mut source: impl Read, bytes: &AtomicUsize) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            return Ok(output);
        }
        let previous = bytes.fetch_add(count, Ordering::Relaxed);
        if previous.saturating_add(count) > OUTPUT_LIMIT {
            return Err(io::Error::other("Required command output exceeds 1 MiB."));
        }
        output.extend_from_slice(&buffer[..count]);
    }
}

fn executable_path(name: &str, root: &Path) -> io::Result<OsString> {
    let path = Path::new(name);
    let path = if path.components().count() > 1 && path.is_relative() {
        root.join(path)
    } else {
        path.to_path_buf()
    };
    if cfg!(windows) {
        match path.extension() {
            None => return Ok(path.with_extension("exe").into_os_string()),
            Some(extension) if extension.eq_ignore_ascii_case("exe") => {}
            Some(_) => {
                return Err(io::Error::other(
                    "Windows required commands must use native .exe files.",
                ));
            }
        }
    }
    Ok(path.into_os_string())
}
