use std::io;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use wayai_core::{
    Command, CommandSink, DeviceInput, DriveControl, InputAction, LaunchSpec, MouseButton,
    PhysicalKey, ScreenPoint, WindowId, request,
};

use crate::answers::Answers;
use crate::desktop::{self, Desktop};
use crate::frames::Frames;
use crate::operation::{Input, Operation};
use crate::request::Request;

/// `BTN_*` in linux/input-event-codes.h.
const BUTTONS: [(u32, MouseButton); 3] = [
    (0x110, MouseButton::Left),
    (0x111, MouseButton::Right),
    (0x112, MouseButton::Middle),
];

/// Says `hello`, then answers requests until there are no more, or until the program does not
/// read the answers any more.
///
/// # Errors
/// The requests cannot be read, or `hello` cannot be written.
pub async fn serve(
    sink: Arc<dyn CommandSink>,
    drive: Arc<DriveControl>,
    hello: Value,
    input: impl AsyncBufRead + Unpin,
    output: impl AsyncWrite + Unpin + Send + 'static,
) -> io::Result<()> {
    let answers = Answers::new(output);
    answers.say(&hello).await?;
    let desktop = desktop::follow(Arc::clone(&sink), Arc::clone(&drive));
    // Ends what still waits for a change when the requests end.
    let mut waiting = JoinSet::new();
    let (asked, asks) = mpsc::unbounded_channel();
    waiting.spawn(send_frames(
        Frames::new(Arc::clone(&sink)),
        asks,
        answers.clone(),
    ));

    let mut lines = input.lines();
    while let Some(line) = lines.next_line().await? {
        let Request { id, operation } = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(err) => {
                tracing::warn!(%err, "a request that cannot be read");
                let line: Value = serde_json::from_str(&line).unwrap_or_default();
                if let Some(id) = line["id"].as_u64()
                    && answers.result(id, Err(err.to_string())).await.is_err()
                {
                    break;
                }
                continue;
            }
        };
        let written = match operation {
            // The task that takes it ends only when nobody reads its answers.
            Operation::Frame => asked.send(id).map_err(io::Error::other),
            Operation::Desktop { seen } => {
                waiting.spawn(send_desktop(id, seen, desktop.clone(), answers.clone()));
                Ok(())
            }
            Operation::Launch {
                command,
                args,
                env,
                cwd,
            } => {
                let spec = LaunchSpec {
                    command,
                    args,
                    env,
                    cwd: cwd.map(Into::into),
                    resolution: None,
                    background: false,
                };
                done(&answers, id, launch(sink.as_ref(), spec).await).await
            }
            Operation::Activate { window } => {
                done(&answers, id, activate(sink.as_ref(), window).await).await
            }
            Operation::Input(input) => {
                done(&answers, id, send_input(sink.as_ref(), &drive, input).await).await
            }
        };
        if written.is_err() {
            break;
        }
        while waiting.try_join_next().is_some() {}
    }
    Ok(())
}

async fn done(
    answers: &Answers<impl AsyncWrite + Unpin>,
    id: u64,
    result: Result<(), String>,
) -> io::Result<()> {
    answers.result(id, result.map(|()| Value::Null)).await
}

async fn send_frames(
    mut frames: Frames,
    mut asks: mpsc::UnboundedReceiver<u64>,
    answers: Answers<impl AsyncWrite + Unpin>,
) {
    while let Some(id) = asks.recv().await {
        let written = match frames.next().await {
            Ok((picture, at)) => {
                let (size, pixels) = (picture.resolution(), picture.rgba());
                let about = json!({
                    "width": size.width(),
                    "height": size.height(),
                    "age_ms": at.elapsed().as_secs_f64() * 1000.0,
                    "bytes": pixels.len(),
                });
                answers
                    .write(&json!({ "id": id, "ok": about }), pixels)
                    .await
            }
            Err(err) => answers.result(id, Err(err.to_string())).await,
        };
        if written.is_err() {
            return;
        }
    }
}

async fn send_desktop(
    id: u64,
    seen: Option<u64>,
    mut desktop: watch::Receiver<Desktop>,
    answers: Answers<impl AsyncWrite + Unpin>,
) {
    let is_new = |desktop: &Desktop| desktop.number > 0 && Some(desktop.number) != seen;
    let report = match desktop.wait_for(is_new).await {
        Ok(report) => serde_json::to_value(&*report).map_err(|err| err.to_string()),
        Err(_) => Err("the compositor has stopped".to_owned()),
    };
    // The loop that reads the requests notices when nobody reads the answers.
    let _ = answers.result(id, report).await;
}

async fn launch(sink: &dyn CommandSink, spec: LaunchSpec) -> Result<(), String> {
    let launched = request(sink, |reply| Command::Launch(spec, reply)).await;
    launched.map(drop).map_err(|err| err.to_string())
}

async fn activate(sink: &dyn CommandSink, window: u64) -> Result<(), String> {
    let id = WindowId::new(window);
    let activated = request(sink, |reply| Command::ActivateWindow(id, reply)).await;
    activated.map_err(|err| err.to_string())
}

async fn send_input(
    sink: &dyn CommandSink,
    drive: &DriveControl,
    input: Input,
) -> Result<(), String> {
    // What was held when the person took over must not stay down.
    let lets_go = matches!(
        input,
        Input::Button { pressed: false, .. } | Input::Key { pressed: false, .. }
    );
    if drive.is_driven() && !lets_go {
        return Err("a person is driving".to_owned());
    }
    let device = match input {
        Input::Text { text } => {
            let action = InputAction::TypeText { text };
            let typed = request(sink, |reply| Command::Input(action, reply)).await;
            return typed.map_err(|err| err.to_string());
        }
        Input::Move { x, y } => DeviceInput::Move {
            to: ScreenPoint::new(x, y),
        },
        Input::Button { button, pressed } => DeviceInput::Button {
            button: button_with(button)?,
            pressed,
        },
        Input::Scroll { dx, dy } => DeviceInput::Scroll { dx, dy },
        Input::Key { key, pressed } => DeviceInput::Key {
            key: PhysicalKey::new(key).map_err(|err| err.to_string())?,
            pressed,
        },
    };
    let sent = request(sink, |reply| Command::DeviceInput(device, reply)).await;
    sent.map_err(|err| err.to_string())
}

fn button_with(code: u32) -> Result<MouseButton, String> {
    let known = BUTTONS.iter().find(|(known, _)| *known == code);
    known
        .map(|(_, button)| *button)
        .ok_or_else(|| format!("no button has the code {code}"))
}
