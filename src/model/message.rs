/// Largest payload prefix kept for display.
pub const PREVIEW_BYTES: usize = 64 * 1024;

pub struct ReceivedMessage {
    pub topic: String,
    pub payload: Vec<u8>,
    pub original_size: usize,
    pub qos: u8,
    pub retained: bool,
}
