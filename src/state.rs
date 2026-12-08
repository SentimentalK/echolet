#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListeningMode {
    #[default]
    Idle,
    Realtime,
    Buffer,
}

impl ListeningMode {
    pub fn is_listening(self) -> bool {
        !matches!(self, ListeningMode::Idle)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    pub listening: bool,
    pub buffer: bool,
    pub running: bool,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            listening: false,
            buffer: false,
            running: true,
        }
    }

    pub fn mode(&self) -> ListeningMode {
        if self.buffer {
            ListeningMode::Buffer
        } else if self.listening {
            ListeningMode::Realtime
        } else {
            ListeningMode::Idle
        }
    }

    pub fn begin_capture(&mut self, mode: ListeningMode) {
        debug_assert!(mode.is_listening(), "begin_capture requires a listening mode");
        match mode {
            ListeningMode::Idle => {}
            ListeningMode::Realtime => {
                self.listening = true;
                self.buffer = false;
            }
            ListeningMode::Buffer => {
                self.listening = true;
                self.buffer = true;
            }
        }
    }

    pub fn end_capture(&mut self) {
        self.listening = false;
        self.buffer = false;
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
