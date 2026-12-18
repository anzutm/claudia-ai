use serde_json::{Value, json};

struct ToolSpec {
    name: &'static str,
    description: &'static str,
    target: ValueKind,
    value: ValueKind,
}

#[derive(Clone, Copy)]
enum ValueKind {
    Empty,
    Text,
    Number,
    OptionalNumber,
    Choice(&'static [&'static str]),
}

impl ValueKind {
    fn schema(self) -> Value {
        match self {
            Self::Empty => json!({"type":"null"}),
            Self::Text => json!({"type":"string","minLength":1}),
            Self::Number => json!({"type":["string","integer"]}),
            Self::OptionalNumber => json!({"type":["string","integer","null"]}),
            Self::Choice(values) => json!({"enum":values}),
        }
    }
}

use ValueKind::{Choice, Empty, Number, OptionalNumber, Text};

const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "read_clipboard",
        description: "Read text only when the latest message explicitly asks about something copied. Both arguments null.",
        target: Empty,
        value: Empty,
    },
    ToolSpec {
        name: "web_search",
        description: "Find current external facts. Target is a short query, value null.",
        target: Text,
        value: Empty,
    },
    ToolSpec {
        name: "set_timer",
        description: "Start a Lucid timer. Target is a label, value is minutes.",
        target: Text,
        value: Number,
    },
    ToolSpec {
        name: "pomodoro_control",
        description: "Control Lucid Pomodoro. Target start, stop, skip, add, status or stopwatch. Minutes only for add.",
        target: Choice(&["start", "stop", "skip", "add", "status", "stopwatch"]),
        value: OptionalNumber,
    },
    ToolSpec {
        name: "set_focus_mode",
        description: "Change Claudia Focus Mode. Target on or off. Optional duration in minutes.",
        target: Choice(&["on", "off"]),
        value: OptionalNumber,
    },
    ToolSpec {
        name: "media_control",
        description: "Control playback. Target play_pause, next or previous, with optional repeat count.",
        target: Choice(&["play_pause", "next", "previous"]),
        value: OptionalNumber,
    },
    ToolSpec {
        name: "copy_to_clipboard",
        description: "Copy text. Target null, value is the text.",
        target: Empty,
        value: Text,
    },
    ToolSpec {
        name: "open_url",
        description: "Open an HTTP or HTTPS URL in the browser. Target URL, value null.",
        target: Text,
        value: Empty,
    },
    ToolSpec {
        name: "create_note",
        description: "Create a note in the configured directory. Target filename.md, value Markdown.",
        target: Text,
        value: Text,
    },
    ToolSpec {
        name: "launch_app",
        description: "Open one installed app or PWA on direct request. Exact name from latest message as target, value null.",
        target: Text,
        value: Empty,
    },
];

pub const TOOL_SECTION: &str = "\n\n[Desktop actions]\n";

pub fn instructions(app_launch_only: bool) -> String {
    let specs = TOOLS
        .iter()
        .filter(|spec| !app_launch_only || spec.name == "launch_app");
    let lines = specs
        .map(|spec| format!("- {}: {}", spec.name, spec.description))
        .collect::<Vec<_>>();
    format!(
        "{TOOL_SECTION}Only propose an action for the latest user request. Include a short reason. Use null for ordinary chat. A proposal is not proof of execution.\n{}",
        lines.join("\n")
    )
}

pub fn known_action(name: &str) -> bool {
    TOOLS.iter().any(|spec| spec.name == name)
}

pub fn names(app_launch_only: bool) -> Vec<&'static str> {
    TOOLS
        .iter()
        .filter(|spec| !app_launch_only || spec.name == "launch_app")
        .map(|spec| spec.name)
        .collect()
}

pub fn schema(enabled: bool, app_launch_only: bool) -> Value {
    let mut options = vec![json!({"type":"null"})];
    if enabled {
        options.extend(
            TOOLS
                .iter()
                .filter(|spec| !app_launch_only || spec.name == "launch_app")
                .map(|spec| {
                    json!({
                        "type":"object",
                        "additionalProperties":false,
                        "required":["action","target","value","reason"],
                        "properties":{
                            "action":{"enum":[spec.name]},
                            "target":spec.target.schema(),
                            "value":spec.value.schema(),
                            "reason":{"type":"string"}
                        }
                    })
                }),
        );
    }
    json!({"anyOf":options})
}

/// A narrow shortcut for complete, unambiguous chat commands. Everything else
/// goes through the normal model proposal and validation path.
pub fn explicit_shortcut(text: &str) -> Option<crate::llm::ToolRequest> {
    let command = text.trim().to_lowercase();
    let (action, target, value) = match command.as_str() {
        "next lagu" | "skip song" | "next track" => ("media_control", "next", None),
        "previous track" | "lagu sebelumnya" => ("media_control", "previous", None),
        "toggle playback" => ("media_control", "play_pause", None),
        _ => {
            let words = command.split_whitespace().collect::<Vec<_>>();
            let [verb, "timer", minutes, unit] = words.as_slice() else {
                return None;
            };
            if !matches!(*verb, "set" | "atur")
                || !matches!(*unit, "menit" | "minutes" | "minute")
                || !minutes
                    .parse::<u32>()
                    .is_ok_and(|duration| (1..=240).contains(&duration))
            {
                return None;
            }
            ("set_timer", "Timer", Some((*minutes).into()))
        }
    };
    Some(crate::llm::ToolRequest {
        action: action.into(),
        target: Some(target.into()),
        value,
        reason: "Requested in your message.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_only_match_complete_commands() {
        assert_eq!(
            explicit_shortcut("atur timer 12 menit")
                .unwrap()
                .value
                .as_deref(),
            Some("12")
        );
        assert_eq!(
            explicit_shortcut("next lagu").unwrap().target.as_deref(),
            Some("next")
        );
        for text in [
            "jangan next lagu",
            "set timer 10 minutes?",
            "> next lagu",
            "atur timer 300 menit",
            "next lagu atau ulangi yang ini",
        ] {
            assert!(explicit_shortcut(text).is_none(), "{text}");
        }
    }
}
