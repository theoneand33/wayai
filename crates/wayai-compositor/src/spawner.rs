use wayai_core::{CompositorFactory, ManagedCompositor};

use crate::{CompositorConfig, spawn};

/// Spawns a fresh compositor from a template [`CompositorConfig`] for each session. Without a
/// `socket_name` each picks a free one; with one, only one session can run at a time.
#[derive(Debug, Clone)]
pub struct CompositorSpawner {
    config: CompositorConfig,
}

impl CompositorSpawner {
    #[must_use]
    pub fn new(config: CompositorConfig) -> Self {
        Self { config }
    }
}

impl CompositorFactory for CompositorSpawner {
    fn spawn(&self) -> Result<Box<dyn ManagedCompositor>, String> {
        let running = spawn(self.config.clone()).map_err(|err| err.to_string())?;
        Ok(Box::new(running))
    }
}
