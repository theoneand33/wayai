//! End-to-end: a program sees and uses the screen over the control connection.

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use support::{TIMEOUT, app_events_until, compositor, list_apps};
use tokio::io::{
    AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf,
};
use tokio::time::timeout;
use wayai_compositor::RunningCompositor;
use wayai_core::DriveControl;

struct Program {
    compositor: RunningCompositor,
    drive: Arc<DriveControl>,
    answers: BufReader<ReadHalf<DuplexStream>>,
    /// `None` once the program has ended.
    requests: Option<WriteHalf<DuplexStream>>,
    server: tokio::task::JoinHandle<std::io::Result<()>>,
    next: u64,
}

impl Program {
    async fn start() -> Self {
        let compositor = compositor(320, 200);
        let drive = Arc::new(DriveControl::new(true));
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let (input, output) = tokio::io::split(theirs);
        let server = tokio::spawn(wayai_control::serve(
            Arc::new(compositor.handle().clone()),
            Arc::clone(&drive),
            json!({ "protocol": wayai_control::PROTOCOL }),
            BufReader::new(input),
            output,
        ));
        let (answers, requests) = tokio::io::split(ours);
        let mut program = Self {
            compositor,
            drive,
            answers: BufReader::new(answers),
            requests: Some(requests),
            server,
            next: 0,
        };
        assert_eq!(program.line().await["protocol"], wayai_control::PROTOCOL);
        program
    }

    async fn line(&mut self) -> Value {
        let mut line = String::new();
        timeout(TIMEOUT, self.answers.read_line(&mut line))
            .await
            .expect("an answer comes in time")
            .expect("the answer can be read");
        serde_json::from_str(&line).expect("an answer is JSON")
    }

    async fn send(&mut self, mut request: Value) {
        self.next += 1;
        request["id"] = self.next.into();
        let requests = self.requests.as_mut().expect("the program runs");
        let line = format!("{request}\n");
        requests
            .write_all(line.as_bytes())
            .await
            .expect("wayai reads");
    }

    async fn ask(&mut self, request: Value) -> Result<Value, String> {
        self.send(request).await;
        self.answer().await
    }

    /// The answer to the last request, when no other is open.
    async fn answer(&mut self) -> Result<Value, String> {
        let answer = self.line().await;
        assert_eq!(answer["id"], self.next);
        match answer["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(answer["ok"].clone()),
        }
    }

    async fn frame(&mut self) -> Vec<u8> {
        let about = self.ask(json!({ "op": "frame" })).await.expect("a frame");
        self.pixels(&about).await
    }

    async fn pixels(&mut self, about: &Value) -> Vec<u8> {
        let length = about["bytes"].as_u64().expect("a length");
        let mut pixels = vec![0; usize::try_from(length).expect("it fits")];
        let read = self.answers.read_exact(&mut pixels);
        read.await.expect("the pixels follow");
        pixels
    }

    /// The desktop once it has so many windows.
    async fn windows(&mut self, count: usize) -> Vec<Value> {
        let mut seen = Value::Null;
        loop {
            let request = json!({ "op": "desktop", "seen": seen });
            let desktop = self.ask(request).await.expect("a report");
            let windows = desktop["windows"].as_array().expect("windows").clone();
            if windows.len() == count && windows.iter().any(|window| window["active"] == true) {
                return windows;
            }
            seen = desktop["number"].clone();
        }
    }

    async fn launch(&mut self) {
        let command = env!("CARGO_BIN_EXE_test-client");
        let launched = self.ask(json!({ "op": "launch", "command": command }));
        launched.await.expect("it starts");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_sees_the_window_and_its_input_reaches_it() {
    let mut program = Program::start().await;
    let empty = program.frame().await;
    assert_eq!(empty.len(), 320 * 200 * 4);
    program.launch().await;
    let windows = program.windows(1).await;
    assert_eq!(
        (&windows[0]["width"], &windows[0]["shown"]),
        (&json!(320), &json!(true))
    );
    assert_ne!(
        program.frame().await,
        empty,
        "the window is in the next picture"
    );

    for request in [
        json!({ "op": "move", "x": 40, "y": 30 }),
        json!({ "op": "button", "button": 0x110, "pressed": true }),
        json!({ "op": "button", "button": 0x110, "pressed": false }),
        json!({ "op": "scroll", "dx": 0, "dy": 60 }),
        json!({ "op": "key", "key": 30, "pressed": true }),
        json!({ "op": "key", "key": 30, "pressed": false }),
    ] {
        program.ask(request).await.expect("the input is taken");
    }
    let handle = program.compositor.handle();
    let app = list_apps(handle)[0].id;
    app_events_until(handle, app, |event| format!("{event:?}").contains("Key"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_still_screen_sends_no_picture_and_holds_nothing_else_up() {
    let mut program = Program::start().await;
    program.frame().await;
    program.send(json!({ "op": "frame" })).await;
    let frame = program.next;
    let early = timeout(Duration::from_millis(300), program.line()).await;
    assert!(early.is_err(), "nothing has changed");

    let command = env!("CARGO_BIN_EXE_test-client");
    program
        .send(json!({ "op": "launch", "command": command }))
        .await;
    assert_eq!(
        program.line().await["id"],
        program.next,
        "it overtakes the picture"
    );
    let answer = program.line().await;
    assert_eq!(answer["id"], frame);
    program.pixels(&answer["ok"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_behind_is_known_and_can_be_brought_to_the_front() {
    let mut program = Program::start().await;
    program.launch().await;
    let first = program.windows(1).await[0]["id"].clone();
    program.launch().await;
    let windows = program.windows(2).await;
    assert_eq!(
        (&windows[0]["id"], &windows[0]["shown"]),
        (&first, &json!(false))
    );
    assert_eq!(windows[1]["active"], true);

    let raise = program
        .ask(json!({ "op": "activate", "window": first }))
        .await;
    raise.expect("it is there");
    loop {
        let windows = program.windows(2).await;
        if windows[1]["id"] == first {
            assert_eq!(
                (&windows[1]["active"], &windows[0]["shown"]),
                (&json!(true), &json!(false))
            );
            break;
        }
    }
    let gone = program.ask(json!({ "op": "activate", "window": 0 })).await;
    assert!(gone.unwrap_err().contains("gone"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_who_drives_has_the_input_for_themselves() {
    let mut program = Program::start().await;
    let press = json!({ "op": "key", "key": 42, "pressed": true });
    program.ask(press.clone()).await.expect("nobody drives");
    let driving = program.drive.start().expect("driving is on");
    assert!(
        program
            .ask(press.clone())
            .await
            .unwrap_err()
            .contains("driving")
    );
    let release = json!({ "op": "key", "key": 42, "pressed": false });
    program.ask(release).await.expect("nothing stays held down");
    let mut desktop = program
        .ask(json!({ "op": "desktop" }))
        .await
        .expect("a report");
    while desktop["driven"] != true {
        let request = json!({ "op": "desktop", "seen": desktop["number"] });
        desktop = program.ask(request).await.expect("a report");
    }
    drop(driving);
    program.ask(press).await.expect("the person has stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_ends_with_the_program_also_while_something_waits() {
    let mut program = Program::start().await;
    program.frame().await;
    let unknown = program.ask(json!({ "op": "no such thing" })).await;
    assert!(unknown.is_err(), "it is told");
    program.send(json!({ "op": "frame" })).await;
    let mut requests = program.requests.take().expect("the program runs");
    requests.shutdown().await.expect("it ends");
    let ended = timeout(TIMEOUT, program.server)
        .await
        .expect("wayai ends too");
    ended.expect("no panic").expect("no error");
}
