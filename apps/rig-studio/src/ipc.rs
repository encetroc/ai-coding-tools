use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcCommand {
    OpenRepo(PathBuf),
    Focus,
}

#[derive(Debug, Serialize, Deserialize)]
struct IpcRequest {
    op: String,
    #[serde(default)]
    path: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct IpcResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Resolves the per-user Unix socket path, honoring `RIG_STUDIO_SOCKET` for isolated tests.
pub fn default_socket_path() -> PathBuf {
    if let Some(override_path) = env::var_os("RIG_STUDIO_SOCKET") {
        if !override_path.is_empty() {
            return PathBuf::from(override_path);
        }
    }
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR") {
        if !runtime_dir.is_empty() {
            return PathBuf::from(runtime_dir).join("rig-studio.sock");
        }
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/rig-studio-{uid}.sock"))
}

fn verify_peer_uid(stream: &UnixStream) -> io::Result<()> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast::<libc::c_void>(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    let my_uid = unsafe { libc::geteuid() };
    if cred.uid != my_uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "peer uid {} does not match current user {}",
                cred.uid, my_uid
            ),
        ));
    }
    Ok(())
}

/// Attempts to forward `repo_path` to an already-running `rig-studio` instance.
///
/// Returns `Ok(true)` if an active same-user instance accepted the request, or
/// `Ok(false)` if no running instance is listening on `socket_path`.
pub fn try_send_open_repo(socket_path: &Path, repo_path: &Path) -> io::Result<bool> {
    let canon = fs::canonicalize(repo_path).unwrap_or_else(|_| repo_path.to_path_buf());
    try_send_request(
        socket_path,
        &IpcRequest {
            op: "open_repo".to_string(),
            path: canon.to_string_lossy().to_string(),
        },
    )
}

/// Attempts to focus an already-running `rig-studio` instance without opening a new repo.
///
/// Returns `Ok(true)` if an active same-user instance accepted the request, or
/// `Ok(false)` if no running instance is listening on `socket_path`.
pub fn try_send_focus(socket_path: &Path) -> io::Result<bool> {
    try_send_request(
        socket_path,
        &IpcRequest {
            op: "focus".to_string(),
            path: String::new(),
        },
    )
}

fn try_send_request(socket_path: &Path, req: &IpcRequest) -> io::Result<bool> {
    let stream = match UnixStream::connect(socket_path) {
        Ok(s) => s,
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(false);
        }
        Err(err) => return Err(err),
    };

    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    verify_peer_uid(&stream)?;

    let mut line =
        serde_json::to_string(req).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    line.push('\n');

    let mut writer = &stream;
    writer.write_all(line.as_bytes())?;
    writer.flush()?;

    let mut reader = BufReader::new(&stream);
    let mut reply_line = String::new();
    reader.read_line(&mut reply_line)?;
    let resp: IpcResponse = serde_json::from_str(reply_line.trim())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if resp.ok {
        Ok(true)
    } else {
        Err(io::Error::other(
            resp.error
                .unwrap_or_else(|| "instance rejected request".into()),
        ))
    }
}

pub struct IpcServer {
    socket_path: PathBuf,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl IpcServer {
    pub fn bind<F>(socket_path: impl AsRef<Path>, on_command: F) -> io::Result<Self>
    where
        F: Fn(IpcCommand) + Send + 'static,
    {
        let socket_path = socket_path.as_ref().to_path_buf();
        if let Some(parent) = socket_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if socket_path.exists() {
            // Only remove a stale socket; refuse to unlink a live listener.
            if UnixStream::connect(&socket_path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "another rig-studio instance is already listening on this socket",
                ));
            }
            let _ = fs::remove_file(&socket_path);
        }

        let listener = UnixListener::bind(&socket_path)?;
        let _ = fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600));
        listener.set_nonblocking(true)?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let handle = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_client(stream, &on_command);
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(40));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });

        Ok(Self {
            socket_path,
            stop,
            handle: Some(handle),
        })
    }
}

fn handle_client<F>(stream: UnixStream, on_command: &F) -> io::Result<()>
where
    F: Fn(IpcCommand),
{
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    verify_peer_uid(&stream)?;

    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;

    let resp = match serde_json::from_str::<IpcRequest>(line.trim()) {
        Ok(req) if req.op == "open_repo" && !req.path.is_empty() => {
            let p = PathBuf::from(&req.path);
            let canon = fs::canonicalize(&p).unwrap_or(p);
            on_command(IpcCommand::OpenRepo(canon));
            IpcResponse {
                ok: true,
                error: None,
            }
        }
        Ok(req) if req.op == "focus" => {
            on_command(IpcCommand::Focus);
            IpcResponse {
                ok: true,
                error: None,
            }
        }
        Ok(req) => IpcResponse {
            ok: false,
            error: Some(format!("unsupported op `{}`", req.op)),
        },
        Err(err) => IpcResponse {
            ok: false,
            error: Some(format!("invalid request: {err}")),
        },
    };

    let mut out =
        serde_json::to_string(&resp).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    out.push('\n');
    let mut writer = &stream;
    writer.write_all(out.as_bytes())?;
    writer.flush()
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.socket_path);
    }
}
