use serde_json::Value;

pub const CHANNEL_EVENT: &str = "VOICE_CHANNEL_SELECT";
pub const CONNECTION_EVENT: &str = "VOICE_CONNECTION_STATUS";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Outside,
    Joining,
    In,
}

#[derive(Default)]
pub struct Observation {
    selected: Option<bool>,
    connected: Option<bool>,
}

impl Observation {
    /// The initial RPC snapshot reports an existing vocal. A transport event received
    /// while subscribing can supply more recent evidence about that connection.
    pub fn initial(&mut self, data: &Value) -> Option<Voice> {
        if self.selected.is_none() {
            self.selected = if data.is_null() {
                Some(false)
            } else {
                data.get("id").and_then(present_id)
            };
            if self.selected == Some(true) && self.connected.is_none() {
                self.connected = Some(true);
            }
        }
        self.current()
    }

    pub fn dispatch(&mut self, packet: &Value) -> Option<Voice> {
        if packet.get("cmd")?.as_str()? != "DISPATCH" {
            return None;
        }
        let data = packet.get("data")?;
        match packet.get("evt")?.as_str()? {
            CHANNEL_EVENT => {
                let id = data.get("channel_id")?;
                if id.is_null() {
                    self.selected = Some(false);
                    self.connected = None;
                } else {
                    self.selected = Some(present_id(id)?);
                }
            }
            CONNECTION_EVENT => {
                let connected = match data.get("state")?.as_str()? {
                    "VOICE_CONNECTED" => true,
                    "AWAITING_ENDPOINT" | "AUTHENTICATING" | "CONNECTING" | "CONNECTED"
                    | "VOICE_CONNECTING" | "ICE_CHECKING" => false,
                    "DISCONNECTED" | "VOICE_DISCONNECTED" | "NO_ROUTE" => {
                        if self.selected == Some(false) {
                            self.connected = None;
                            return self.current();
                        }
                        false
                    }
                    _ => return None,
                };
                // A late completion after an explicit leave must not arm the next
                // selection. A new transport attempt may precede the channel event.
                if !connected || self.selected != Some(false) || self.connected == Some(false) {
                    self.connected = Some(connected);
                }
            }
            _ => return None,
        }
        self.current()
    }

    fn current(&self) -> Option<Voice> {
        match (self.selected?, self.connected) {
            (false, _) => Some(Voice::Outside),
            (true, Some(true)) => Some(Voice::In),
            (true, _) => Some(Voice::Joining),
        }
    }
}

fn present_id(id: &Value) -> Option<bool> {
    id.as_str().filter(|id| !id.is_empty()).map(|_| true)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn select(channel: Value) -> Value {
        json!({"cmd":"DISPATCH", "evt":CHANNEL_EVENT,"data":{"channel_id":channel}})
    }

    fn transport(state: &str) -> Value {
        json!({"cmd":"DISPATCH", "evt":CONNECTION_EVENT,"data":{"state":state}})
    }

    #[test]
    fn only_a_confirmed_transport_triggers_a_new_vocal() {
        let mut voice = Observation::default();
        assert_eq!(voice.initial(&Value::Null), Some(Voice::Outside));
        assert_eq!(voice.dispatch(&select(json!("12"))), Some(Voice::Joining));
        assert_eq!(
            voice.dispatch(&transport("CONNECTED")),
            Some(Voice::Joining)
        );
        assert_eq!(
            voice.dispatch(&transport("VOICE_CONNECTED")),
            Some(Voice::In)
        );
        assert_eq!(
            voice.dispatch(&transport("VOICE_DISCONNECTED")),
            Some(Voice::Joining)
        );
        assert_eq!(voice.dispatch(&select(Value::Null)), Some(Voice::Outside));
        assert_eq!(
            voice.dispatch(&transport("VOICE_CONNECTED")),
            Some(Voice::Outside)
        );
        assert_eq!(voice.dispatch(&select(json!("24"))), Some(Voice::Joining));
    }

    #[test]
    fn initial_snapshot_supports_an_existing_vocal_and_respects_newer_events() {
        let mut voice = Observation::default();
        assert_eq!(voice.initial(&json!({"id":"12"})), Some(Voice::In));
        let mut voice = Observation::default();
        assert_eq!(voice.dispatch(&transport("CONNECTING")), None);
        assert_eq!(voice.initial(&json!({"id":"12"})), Some(Voice::Joining));
        let mut voice = Observation::default();
        assert_eq!(voice.dispatch(&select(Value::Null)), Some(Voice::Outside));
        assert_eq!(voice.initial(&json!({"id":"12"})), Some(Voice::Outside));
    }
}
