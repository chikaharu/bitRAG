use std::fs;

const DEFAULT_MARKER_PATH: &str = "/tmp/bitrag-cascade.done";

pub struct CascadeGuard {
    marker_path: String,
}

impl CascadeGuard {
    pub fn new() -> Self {
        let marker_path = std::env::var("BITRAG_CASCADE_DONE")
            .unwrap_or_else(|_| DEFAULT_MARKER_PATH.to_string());
        CascadeGuard { marker_path }
    }
}

impl Drop for CascadeGuard {
    fn drop(&mut self) {
        let _ = fs::write(&self.marker_path, "done");
    }
}
