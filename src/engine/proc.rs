// Child process handling: spawning without a shell, line streaming, tree termination

use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MAX_LINE: usize = 64 * 1024;

pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub struct Proc {
    child: Mutex<Child>,
    pid: u32,
}

impl Proc {
    pub fn spawn(mut cmd: Command) -> io::Result<(Arc<Proc>, Option<std::process::ChildStdout>, Option<std::process::ChildStderr>)> {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn()?;
        let out = child.stdout.take();
        let err = child.stderr.take();
        let pid = child.id();
        Ok((
            Arc::new(Proc {
                child: Mutex::new(child),
                pid,
            }),
            out,
            err,
        ))
    }

    pub fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        self.child.lock().unwrap_or_else(|p| p.into_inner()).try_wait()
    }

    pub fn wait_polling(&self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            thread::sleep(Duration::from_millis(40));
        }
    }

    // Ends just this process, without waiting; for tools that have no children
    pub fn kill(&self) {
        let mut child = self.child.lock().unwrap_or_else(|p| p.into_inner());
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
        }
    }

    // Terminates the whole process tree (yt-dlp spawns ffmpeg children)
    pub fn kill_tree(&self) {
        let mut child = self.child.lock().unwrap_or_else(|p| p.into_inner());
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        #[cfg(unix)]
        {
            // The child is not reaped yet, so its pid (= process group id) cannot have been reused
            let pgid = self.pid as libc::pid_t;
            unsafe {
                libc::kill(-pgid, libc::SIGTERM);
            }
            drop(child);
            let deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < deadline {
                if !matches!(self.try_wait(), Ok(None)) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            // Also catches orphaned grandchildren that ignored SIGTERM
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
        }
        #[cfg(windows)]
        {
            let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            let taskkill = Path::new(&system_root).join("System32").join("taskkill.exe");
            let ok = command(&taskkill)
                .args(["/PID", &self.pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                let _ = child.kill();
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = child.kill();
        }
    }
}

#[derive(Debug)]
pub enum Line {
    Out(String),
    Err(String),
}

fn pump<R: Read + Send + 'static>(reader: R, tx: mpsc::Sender<Line>, is_err: bool) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut buf = Vec::with_capacity(1024);
        loop {
            buf.clear();
            match read_line_capped(&mut reader, &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&buf);
                    for piece in text.split('\r') {
                        let piece = piece.trim_end_matches(['\n', '\r']);
                        if piece.is_empty() {
                            continue;
                        }
                        let line = if is_err {
                            Line::Err(piece.to_string())
                        } else {
                            Line::Out(piece.to_string())
                        };
                        if tx.send(line).is_err() {
                            return;
                        }
                    }
                }
            }
        }
    })
}

// Reads one line but never buffers more than MAX_LINE bytes of it
fn read_line_capped<R: BufRead>(reader: &mut R, buf: &mut Vec<u8>) -> io::Result<usize> {
    let mut total = 0;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total);
        }
        let (consume, done) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (available.len(), false),
        };
        let room = MAX_LINE.saturating_sub(buf.len());
        buf.extend_from_slice(&available[..consume.min(room)]);
        reader.consume(consume);
        total += consume;
        if done {
            return Ok(total);
        }
    }
}

pub struct RunResult {
    pub status: ExitStatus,
    pub stderr_tail: Vec<String>,
}

// Runs a command, streaming each output line to `on_line`; the cancel flag kills the tree
pub fn run_streaming(
    cmd: Command,
    cancel: &AtomicBool,
    slot: &Mutex<Option<Arc<Proc>>>,
    mut on_line: impl FnMut(&Line),
) -> io::Result<RunResult> {
    if cancel.load(Ordering::SeqCst) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
    }
    let (proc_, out, err) = Proc::spawn(cmd)?;
    *slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(proc_.clone());
    if cancel.load(Ordering::SeqCst) {
        proc_.kill_tree();
    }
    let (tx, rx) = mpsc::channel();
    let mut handles = Vec::new();
    if let Some(out) = out {
        handles.push(pump(out, tx.clone(), false));
    }
    if let Some(err) = err {
        handles.push(pump(err, tx.clone(), true));
    }
    drop(tx);
    let mut tail: std::collections::VecDeque<String> = std::collections::VecDeque::with_capacity(60);
    for line in rx {
        if let Line::Err(s) = &line {
            if tail.len() >= 60 {
                tail.pop_front();
            }
            tail.push_back(s.clone());
        }
        on_line(&line);
    }
    let tail: Vec<String> = tail.into();
    for h in handles {
        let _ = h.join();
    }
    let status = proc_.wait_polling();
    *slot.lock().unwrap_or_else(|p| p.into_inner()) = None;
    Ok(RunResult {
        status: status?,
        stderr_tail: tail,
    })
}

pub struct Captured {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

// Runs a command to completion with a timeout and bounded output buffers
pub fn run_capture<I, S>(program: &Path, args: I, timeout: Duration, max_stdout: usize) -> io::Result<Captured>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut cmd = command(program);
    cmd.args(args);
    run_capture_cmd(cmd, timeout, max_stdout, None)
}

pub fn run_capture_cmd(
    cmd: Command,
    timeout: Duration,
    max_stdout: usize,
    slot: Option<&Mutex<Option<Arc<Proc>>>>,
) -> io::Result<Captured> {
    let (proc_, out, err) = Proc::spawn(cmd)?;
    if let Some(slot) = slot {
        *slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(proc_.clone());
    }
    let read_bounded = |r: Option<Box<dyn Read + Send>>, cap: usize| {
        thread::spawn(move || {
            let mut data = Vec::new();
            if let Some(r) = r {
                let mut limited = r.take(cap as u64);
                let _ = limited.read_to_end(&mut data);
                let mut rest = limited.into_inner();
                let _ = io::copy(&mut rest, &mut io::sink());
            }
            data
        })
    };
    let h_out = read_bounded(out.map(|o| Box::new(o) as Box<dyn Read + Send>), max_stdout);
    let h_err = read_bounded(err.map(|e| Box::new(e) as Box<dyn Read + Send>), 256 * 1024);
    let started = Instant::now();
    let flag = Arc::new(AtomicBool::new(false));
    let watchdog = {
        let p = proc_.clone();
        let flag = flag.clone();
        // Returns true only if it actually had to terminate the process
        thread::spawn(move || {
            while started.elapsed() < timeout {
                if flag.load(Ordering::SeqCst) {
                    return false;
                }
                thread::sleep(Duration::from_millis(50));
            }
            if flag.load(Ordering::SeqCst) || !matches!(p.try_wait(), Ok(None)) {
                return false;
            }
            p.kill_tree();
            true
        })
    };
    let stdout = h_out.join().unwrap_or_default();
    let stderr = h_err.join().unwrap_or_default();
    let status = proc_.wait_polling();
    flag.store(true, Ordering::SeqCst);
    let timed_out = watchdog.join().unwrap_or(false);
    if let Some(slot) = slot {
        *slot.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
    let status = status?;
    if timed_out {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "process timed out"));
    }
    Ok(Captured { status, stdout, stderr })
}
