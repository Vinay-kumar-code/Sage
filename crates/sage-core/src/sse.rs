//! Bounded, incremental EventSource decoding shared by Hermes and MCP.
#[derive(Default, Debug)]
pub struct Event {
    pub name: String,
    pub data: String,
    pub id: String,
}

#[derive(Default)]
pub struct Decoder {
    pending: Vec<u8>,
    event: Event,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Event>, &'static str> {
        let mut events = Vec::new();
        for &b in bytes {
            if self.pending.len() + self.event.data.len() > 2 * 1024 * 1024 {
                return Err("SSE event too large");
            }
            if b != b'\n' {
                self.pending.push(b);
                continue;
            }
            let line = std::str::from_utf8(&self.pending)
                .map_err(|_| "Invalid SSE text")?
                .trim_end_matches('\r');
            if line.is_empty() {
                if !self.event.data.is_empty() {
                    self.event.data.pop();
                    events.push(std::mem::take(&mut self.event));
                } else {
                    self.event = Event::default()
                }
            } else if let Some((key, value)) = line.split_once(':') {
                let v = value.strip_prefix(' ').unwrap_or(value);
                match key {
                    "data" => {
                        self.event.data.push_str(v);
                        self.event.data.push('\n')
                    }
                    "event" => self.event.name = v.into(),
                    "id" => self.event.id = v.into(),
                    _ => {}
                }
            }
            self.pending.clear();
        }
        Ok(events)
    }
}
#[test]
fn fragmented_utf8_and_crlf() {
    let mut decoder = Decoder::default();
    let mut events = Vec::new();
    for b in ": ping\r\nevent: message\r\ndata: café\r\ndata: ok\r\n\r\n".as_bytes() {
        events.extend(decoder.push(&[*b]).unwrap());
    }
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].data, "café\nok");
}
