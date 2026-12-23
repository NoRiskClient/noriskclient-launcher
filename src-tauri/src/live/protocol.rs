use serde_json::Value;
use uuid::Uuid;

const TOKEN_CLOSE_CODE: u16 = 1008;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayClient {
    Launcher,
    Mobile,
}

impl GatewayClient {
    pub fn current() -> Self {
        if cfg!(any(target_os = "ios", target_os = "android")) {
            Self::Mobile
        } else {
            Self::Launcher
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Launcher => "launcher",
            Self::Mobile => "mobile",
        }
    }
}

pub fn gateway_url(is_experimental: bool, client: GatewayClient, player: &Uuid) -> Option<String> {
    is_experimental.then(|| {
        crate::utils::api_base::ws_url(true, &format!("{}/ws?uuid={player}&broker=nats", client.path()))
    })
}

pub fn parse_frame(text: &str) -> Option<(&str, Value)> {
    let mut parts = text.trim_end().splitn(3, ' ');
    let channel = parts.next()?;
    parts.next()?;
    let payload = serde_json::from_str(parts.next()?).ok()?;
    Some((channel, payload))
}

pub fn typing_frame(chat_id: &str) -> String {
    format!("nrc_chat:typing {}", serde_json::json!({ "chatId": chat_id }))
}

pub fn app_event(channel: &str, payload: Value) -> Option<(&'static str, Value)> {
    let event = match channel {
        "nrc_friends:friend_online" => "friends:friend_online",
        "nrc_friends:friend_offline" => "friends:friend_offline",
        "nrc_friends:friend_changed_online_state" => "friends:status_changed",
        "nrc_friends:friend_request" => "friends:request_received",
        "nrc_friends:server_change" => "friends:server_changed",
        "nrc_chat:presence" => "friends:presence",
        "nrc_chat:clients" => "friends:clients",
        "nrc_chat:message" | "messaging:message_received" => "chat:message_received",
        "nrc_chat:message_updated" | "messaging:message_updated" => "chat:message_updated",
        "nrc_chat:message_deleted" | "messaging:message_deleted" => "chat:message_deleted",
        "nrc_chat:typing" | "messaging:user_typing" => "chat:user_typing",
        "nrc_chat:read" => "chat:read",
        "nrc_chat:chat" | "messaging:chat_created" => "chat:created",
        "nrc_chat:removed" => "chat:removed",
        _ => return None,
    };
    if event.starts_with("chat:") {
        return Some((event, crate::friends::chat::live::normalize(channel, payload)?));
    }
    Some((event, payload))
}

pub fn should_refresh_token(code: u16, reason: &str) -> bool {
    code == TOKEN_CLOSE_CODE && matches!(reason, "token_expired" | "token_invalid")
}
