//! `--control`: one screen for the program that started wayai, and the viewer to watch it.
//! See [`wayai_control`].

use std::net::SocketAddr;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde_json::json;
use tokio::io::BufReader;
use tokio::net::TcpListener;
use tokio::net::unix::pipe;
use tokio_util::sync::CancellationToken;
use wayai_access::{Access, Token};
use wayai_compositor::{CompositorConfig, CompositorSpawner};
use wayai_core::Resolution;
use wayai_find::{A11yBus, SessionBus};
use wayai_sessions::{SessionLease, SessionRegistry, SessionRegistryConfig};

const SOCKET: &str = "wayai-control";
const SESSION: &str = "control";

pub struct Options {
    pub resolution: Resolution,
    pub listen: SocketAddr,
    pub drive_enabled: bool,
    pub recordings: PathBuf,
    pub ocr_lang: String,
    /// The accessibility bus belongs to the caller, which has put it into `compositor` too.
    pub accessibility: Option<A11yBus>,
    pub compositor: CompositorConfig,
}

/// Runs until the program closes its end or `shutdown`.
pub async fn run(mut options: Options, shutdown: CancellationToken) -> Result<()> {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    let bus = SessionBus::start(runtime_dir.as_ref(), SOCKET)?;
    options.compositor.app_env.extend(bus.app_env());
    options.compositor.socket_name = Some(SOCKET.to_owned());
    let registry = SessionRegistry::new(
        Arc::new(CompositorSpawner::new(options.compositor.clone())),
        SessionRegistryConfig {
            drive_enabled: options.drive_enabled,
            recordings_root: options.recordings.clone(),
            max_sessions: 1,
            idle_timeout: None,
            auto_record: None,
            default_resolution: options.resolution,
        },
    );
    let lease = registry.open(Some(SESSION), None).await?;
    let served = serve(&options, &registry, &lease, shutdown).await;
    drop(lease);
    registry.shutdown_all().await;
    served
}

async fn serve(
    options: &Options,
    registry: &Arc<SessionRegistry>,
    lease: &SessionLease,
    shutdown: CancellationToken,
) -> Result<()> {
    let listener = TcpListener::bind(options.listen)
        .await
        .with_context(|| format!("could not listen on {}", options.listen))?;
    let address = listener.local_addr()?;
    let token = Token::generate()?;
    let hello = json!({
        "protocol": wayai_control::PROTOCOL,
        "width": options.resolution.width(),
        "height": options.resolution.height(),
        "accessibility": options.accessibility.as_ref().map(A11yBus::address),
        // Somebody who only watches must not change the size under the program's hands.
        "viewer": format!("http://{address}/view/sessions/{SESSION}?autofit=0&token={}", token.expose()),
    });
    let access = Access::with_token(token, "the address from the program that started wayai")?;
    let viewer = access.protect(wayai_viewer::sessions_router(
        Arc::clone(registry),
        &options.ocr_lang,
        address.ip().is_loopback(),
    ));

    let input = pipe::Receiver::from_owned_fd(std::io::stdin().as_fd().try_clone_to_owned()?)
        .context("--control needs a pipe as stdin")?;
    let output = pipe::Sender::from_owned_fd(std::io::stdout().as_fd().try_clone_to_owned()?)
        .context("--control needs a pipe as stdout")?;
    let session = lease.session();
    let requests = wayai_control::serve(
        session.sink(),
        session.drive(),
        hello,
        BufReader::new(input),
        output,
    );
    tokio::select! {
        served = requests => served.context("the control connection failed"),
        served = axum::serve(listener, viewer) => served.context("the viewer failed"),
        () = shutdown.cancelled() => Ok(()),
    }
}
