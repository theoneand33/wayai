use serde::Deserialize;

/// What the program can ask for. Places are output pixels.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    Launch {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: Vec<(String, String)>,
        #[serde(default)]
        cwd: Option<String>,
    },
    /// Brings a window to the front.
    Activate { window: u64 },
    /// The windows and who drives, once that differs from the answer with the number `seen`.
    Desktop {
        #[serde(default)]
        seen: Option<u64>,
    },
    /// The next picture after the last one that was sent, once the screen has changed.
    Frame,
    #[serde(untagged)]
    Input(Input),
}

/// What a person driving in the viewer takes away.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Input {
    Move {
        x: u32,
        y: u32,
    },
    /// `button` and `key` are Linux input event codes.
    Button {
        button: u32,
        pressed: bool,
    },
    /// In 120ths of a wheel step.
    Scroll {
        dx: i32,
        dy: i32,
    },
    Key {
        key: u16,
        pressed: bool,
    },
    Text {
        text: String,
    },
}
