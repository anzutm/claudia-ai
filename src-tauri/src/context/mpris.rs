use serde::Serialize;
use std::time::Duration;

use super::run_cmd_with_timeout;

const MPRIS_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MprisContext {
    pub status: String,
    pub player: String,
    pub artist: String,
    pub title: String,
}

pub fn parse_playerctl_output(raw: &str) -> Option<MprisContext> {
    let line = raw.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }

    let mut parts = line.splitn(4, "||");
    let status = parts.next()?.trim();
    let player = parts.next()?.trim();
    let artist = parts.next()?.trim();
    let title = parts.next()?.trim();

    if status.eq_ignore_ascii_case("stopped") || title.is_empty() {
        return None;
    }

    Some(MprisContext {
        status: status.to_string(),
        player: player.to_string(),
        artist: artist.to_string(),
        title: title.to_string(),
    })
}

pub async fn read_mpris_context() -> Option<MprisContext> {
    let raw = run_cmd_with_timeout(
        "playerctl",
        &[
            "metadata",
            "--format",
            "{{status}}||{{playerName}}||{{artist}}||{{title}}",
        ],
        MPRIS_TIMEOUT,
    )
    .await?;

    parse_playerctl_output(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_playing_mpris_metadata() {
        let raw = "Playing||chromium||Kalla Hari||Silver Palace";
        let parsed = parse_playerctl_output(raw).expect("should parse playing metadata");
        assert_eq!(parsed.status, "Playing");
        assert_eq!(parsed.player, "chromium");
        assert_eq!(parsed.artist, "Kalla Hari");
        assert_eq!(parsed.title, "Silver Palace");
    }

    #[test]
    fn ignores_stopped_or_empty_title() {
        assert_eq!(
            parse_playerctl_output("Stopped||spotify||Artist||Track"),
            None
        );
        assert_eq!(parse_playerctl_output("Playing||spotify||Artist||"), None);
        assert_eq!(parse_playerctl_output("malformed"), None);
        assert_eq!(parse_playerctl_output(""), None);
    }
}
