use super::identity;
use smappservice_rs::{AppService, ServiceStatus, ServiceType};
use std::{
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::fs::{FileTypeExt, MetadataExt},
    },
    path::Path,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
};

const PLIST: &str = "com.nodecloak.application-proxy.plist";
pub(super) const SOCKET: &str = "/private/var/run/com.nodecloak.application-proxy.sock";
const APPROVAL: &str =
    "请在系统设置 → 通用 → 登录项与扩展中允许 NodeCloak 的后台活动，然后再次开启应用代理。";
const START_TIMEOUT: Duration = Duration::from_secs(12);

/// The release bundle supplies a signed spawn constraint, which requires
/// macOS 14+. Older systems and development builds use the transient helper.
pub(super) fn available(executable: &Path) -> Result<bool, String> {
    let Some(bundle) = executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
    else {
        return Ok(false);
    };
    if !bundle
        .join("Contents/Library/LaunchDaemons")
        .join(PLIST)
        .is_file()
    {
        return Ok(false);
    }
    let output = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .map_err(|_| "无法读取 macOS 版本")?;
    if !output.status.success() {
        return Err("无法读取 macOS 版本".into());
    }
    let version = String::from_utf8_lossy(&output.stdout);
    version
        .trim()
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .map(|major| major >= 14)
        .ok_or_else(|| "无法读取 macOS 版本".into())
}

pub(super) fn authorize() -> Result<(), String> {
    let service = AppService::new(ServiceType::Daemon { plist_name: PLIST });
    match service.status() {
        ServiceStatus::Enabled => return Ok(()),
        ServiceStatus::RequiresApproval => (),
        ServiceStatus::NotRegistered | ServiceStatus::NotFound => {
            let registration = service.register();
            match service.status() {
                ServiceStatus::Enabled => return Ok(()),
                ServiceStatus::RequiresApproval => (),
                _ => {
                    registration
                        .map_err(|error| format!("无法注册 macOS 应用代理服务（{error}）"))?;
                    return Err(
                        "macOS 应用代理服务未就绪，请将 NodeCloak 安装到「应用程序」后重试".into(),
                    );
                }
            }
        }
    }
    AppService::open_system_settings_login_items();
    Err(APPROVAL.into())
}

pub(super) async fn request_session(
    path: &Path,
    suffix: &str,
) -> Result<std::os::unix::net::UnixStream, String> {
    let mut stream = tokio::time::timeout(START_TIMEOUT, async {
        loop {
            if let Ok(metadata) = std::fs::symlink_metadata(path) {
                if !metadata.file_type().is_socket() || metadata.uid() != 0 {
                    return Err("macOS 应用代理服务通道身份无效");
                }
                if let Ok(stream) = UnixStream::connect(path).await {
                    return Ok(stream);
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .map_err(|_| "macOS 应用代理服务未启动，请检查系统设置中的后台活动授权")??;
    // The rendezvous carries only the generated identifier. All configuration
    // stays on the reverse connection with mutual audit-token authentication.
    tokio::time::timeout(Duration::from_secs(2), stream.write_all(suffix.as_bytes()))
        .await
        .map_err(|_| "macOS 应用代理服务请求超时")?
        .map_err(|_| "macOS 应用代理服务请求失败")?;
    stream
        .into_std()
        .map_err(|_| "无法监控 macOS 应用代理会话".into())
}

pub(super) fn session_open(stream: &std::os::unix::net::UnixStream) -> bool {
    let mut byte = 0u8;
    // The daemon writes nothing here and closes the socket after teardown.
    let result = unsafe {
        libc::recv(
            stream.as_raw_fd(),
            (&mut byte as *mut u8).cast(),
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    result < 0
        && matches!(
            std::io::Error::last_os_error().kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
        )
}

extern "C" {
    fn launch_activate_socket(
        name: *const libc::c_char,
        fds: *mut *mut libc::c_int,
        count: *mut usize,
    ) -> libc::c_int;
}

fn launchd_listener() -> Result<UnixListener, String> {
    let (mut descriptors, mut count) = (std::ptr::null_mut(), 0);
    let error =
        unsafe { launch_activate_socket(c"Control".as_ptr(), &mut descriptors, &mut count) };
    if error != 0 || descriptors.is_null() {
        return Err(format!("无法获取 launchd 应用代理通道（{error}）"));
    }
    let sockets: Vec<_> = unsafe {
        let sockets = std::slice::from_raw_parts(descriptors, count)
            .iter()
            .map(|&fd| OwnedFd::from_raw_fd(fd))
            .collect();
        libc::free(descriptors.cast());
        sockets
    };
    let [socket]: [OwnedFd; 1] = sockets
        .try_into()
        .map_err(|_| "launchd 应用代理通道数量无效")?;
    if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err("无法限制应用代理监听通道继承".into());
    }
    let listener = std::os::unix::net::UnixListener::from(socket);
    listener
        .set_nonblocking(true)
        .map_err(|_| "无法设置应用代理监听通道")?;
    UnixListener::from_std(listener).map_err(|_| "无法连接 launchd 应用代理通道".into())
}

pub(crate) async fn run() -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("应用代理辅助服务必须由 macOS 启动".into());
    }
    let listener = launchd_listener()?;
    let hash = identity::live_hash()?;
    while let Ok(connection) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await
    {
        let (mut stream, _) = connection.map_err(|_| "无法接收应用代理服务请求")?;
        let Ok(peer) = identity::peer(&stream, &hash, None, None) else {
            continue;
        };
        let mut identifier = [0; 36];
        if !matches!(
            tokio::time::timeout(Duration::from_secs(2), stream.read_exact(&mut identifier)).await,
            Ok(Ok(_))
        ) {
            continue;
        }
        let Ok(suffix) = std::str::from_utf8(&identifier) else {
            continue;
        };
        if !super::super::config::valid_id(suffix) {
            continue;
        }
        let directory = tempfile::Builder::new()
            .prefix("nodecloak-ap-session.")
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in("/private/var/run")
            .map_err(|_| "无法创建受保护的应用代理会话目录")?;
        if let Err(error) =
            super::super::helper::run_registered(suffix, peer.pid, directory.path().to_owned())
                .await
        {
            eprintln!("NodeCloak application proxy: {error}");
        }
        // Close the rendezvous only after the core, routes and files have been released.
        drop(directory);
        drop(stream);
    }
    Ok(())
}
