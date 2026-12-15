use reqwest::header::USER_AGENT;
use std::time::Duration;

use crate::llm::shared_llm_client;

const SEARCH_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_RESULTS: usize = 5;
const MAX_OUTPUT_CHARS: usize = 1800;
const DESKTOP_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResultItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

fn percent_encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for byte in raw.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push_str(&format!("{:02X}", other));
            }
        }
    }
    out
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn decode_ddg_redirect_url(raw_href: &str) -> String {
    let unescaped = decode_html_entities(raw_href.trim());
    if let Some(idx) = unescaped.find("uddg=") {
        let rest = &unescaped[idx + "uddg=".len()..];
        let encoded = rest.split('&').next().unwrap_or(rest);
        let decoded = percent_decode(encoded);
        if decoded.starts_with("http://") || decoded.starts_with("https://") {
            return decoded;
        }
    }
    if unescaped.starts_with("//") {
        return format!("https:{}", unescaped);
    }
    unescaped
}

pub fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx..];
        if let Some(semi_idx) = after_amp.find(';') {
            if semi_idx <= 12 {
                let entity = &after_amp[..=semi_idx];
                let replacement = match entity {
                    "&amp;" => Some("&".to_string()),
                    "&lt;" => Some("<".to_string()),
                    "&gt;" => Some(">".to_string()),
                    "&quot;" => Some("\"".to_string()),
                    "&#39;" | "&#x27;" | "&apos;" => Some("'".to_string()),
                    "&nbsp;" => Some(" ".to_string()),
                    _ if entity.starts_with("&#x") || entity.starts_with("&#X") => {
                        u32::from_str_radix(&entity[3..entity.len() - 1], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    _ if entity.starts_with("&#") => entity[2..entity.len() - 1]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string()),
                    _ => None,
                };

                if let Some(rep) = replacement {
                    out.push_str(&rep);
                    rest = &after_amp[semi_idx + 1..];
                    continue;
                }
            }
        }

        out.push('&');
        rest = &rest[amp_idx + 1..];
    }

    out.push_str(rest);
    out
}

pub fn strip_html_and_decode_entities(raw_html: &str) -> String {
    let mut no_tags = String::with_capacity(raw_html.len());
    let mut in_tag = false;
    for ch in raw_html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                no_tags.push(' ');
            }
            _ if !in_tag => no_tags.push(ch),
            _ => {}
        }
    }

    let decoded = decode_html_entities(&no_tags);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_attr_value(tag: &str, attr_name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{}=", attr_name.to_ascii_lowercase());
    let idx = lower.find(&needle)?;
    let after = tag[idx + needle.len()..].trim_start();
    let quote = after.chars().next()?;
    if quote == '"' || quote == '\'' {
        let rest = &after[1..];
        let end = rest.find(quote)?;
        Some(rest[..end].to_string())
    } else {
        let end = after
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(after.len());
        Some(after[..end].to_string())
    }
}

pub fn parse_duckduckgo_html(html: &str, max_results: usize) -> Vec<SearchResultItem> {
    let mut results = Vec::new();
    let mut cursor = 0usize;

    while results.len() < max_results && cursor < html.len() {
        let Some(rel_idx) = html[cursor..].find("result__a") else {
            break;
        };
        let marker_idx = cursor + rel_idx;

        let tag_start = html[..marker_idx].rfind('<').unwrap_or(marker_idx);
        let Some(tag_end_rel) = html[marker_idx..].find('>') else {
            break;
        };
        let tag_end = marker_idx + tag_end_rel;
        let open_tag = &html[tag_start..=tag_end];

        let Some(close_a_rel) = html[tag_end + 1..].find("</a>") else {
            cursor = tag_end + 1;
            continue;
        };
        let close_a = tag_end + 1 + close_a_rel;
        let title = strip_html_and_decode_entities(&html[tag_end + 1..close_a]);
        let url = extract_attr_value(open_tag, "href")
            .map(|href| decode_ddg_redirect_url(&href))
            .unwrap_or_default();

        let next_result_rel = html[close_a..].find("result__a").unwrap_or(html.len() - close_a);
        let block = &html[close_a..close_a + next_result_rel];
        let snippet = if let Some(snip_idx) = block.find("result__snippet") {
            if let Some(snip_open_end) = block[snip_idx..].find('>') {
                let after_open = &block[snip_idx + snip_open_end + 1..];
                let snip_close = after_open
                    .find("</a>")
                    .or_else(|| after_open.find("</div>"))
                    .or_else(|| after_open.find("</td>"))
                    .unwrap_or_else(|| after_open.len().min(500));
                strip_html_and_decode_entities(&after_open[..snip_close])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        if !title.is_empty() && !url.is_empty() {
            results.push(SearchResultItem {
                title,
                url,
                snippet,
            });
        }

        cursor = close_a + 4;
    }

    results
}

fn parse_duckduckgo_lite(html: &str, max_results: usize) -> Vec<SearchResultItem> {
    let mut results = Vec::new();
    let mut cursor = 0usize;

    while results.len() < max_results && cursor < html.len() {
        let Some(rel_idx) = html[cursor..].find("result-link") else {
            break;
        };
        let marker_idx = cursor + rel_idx;
        let tag_start = html[..marker_idx].rfind('<').unwrap_or(marker_idx);
        let Some(tag_end_rel) = html[marker_idx..].find('>') else {
            break;
        };
        let tag_end = marker_idx + tag_end_rel;
        let open_tag = &html[tag_start..=tag_end];

        let Some(close_a_rel) = html[tag_end + 1..].find("</a>") else {
            cursor = tag_end + 1;
            continue;
        };
        let close_a = tag_end + 1 + close_a_rel;
        let title = strip_html_and_decode_entities(&html[tag_end + 1..close_a]);
        let url = extract_attr_value(open_tag, "href")
            .map(|href| decode_ddg_redirect_url(&href))
            .unwrap_or_default();

        let next_rel = html[close_a..].find("result-link").unwrap_or(html.len() - close_a);
        let block = &html[close_a..close_a + next_rel];
        let snippet = if let Some(snip_idx) = block.find("result-snippet") {
            if let Some(snip_open_end) = block[snip_idx..].find('>') {
                let after_open = &block[snip_idx + snip_open_end + 1..];
                let snip_close = after_open
                    .find("</td>")
                    .unwrap_or_else(|| after_open.len().min(500));
                strip_html_and_decode_entities(&after_open[..snip_close])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        if !title.is_empty() && !url.is_empty() {
            results.push(SearchResultItem {
                title,
                url,
                snippet,
            });
        }

        cursor = close_a + 4;
    }

    results
}

pub fn format_search_results(query: &str, items: &[SearchResultItem], max_chars: usize) -> String {
    if items.is_empty() {
        return format!("Tidak ada hasil pencarian yang ditemukan untuk \"{}\".", query);
    }

    let mut out = format!("Hasil pencarian web untuk \"{}\":\n", query);
    for (idx, item) in items.iter().enumerate() {
        let entry = if item.snippet.is_empty() {
            format!("{}. {} ({})\n", idx + 1, item.title, item.url)
        } else {
            format!(
                "{}. {} ({})\n   {}\n",
                idx + 1,
                item.title,
                item.url,
                item.snippet
            )
        };
        if out.chars().count() + entry.chars().count() > max_chars {
            break;
        }
        out.push_str(&entry);
    }

    let mut chars = out.trim_end().chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    truncated
}

async fn fetch_search_page(url: &str) -> Result<String, String> {
    let client = shared_llm_client().map_err(|err| err.to_user_message())?;
    let resp = client
        .get(url)
        .timeout(SEARCH_TIMEOUT)
        .header(USER_AGENT, DESKTOP_USER_AGENT)
        .header("Accept-Language", "en-US,en;q=0.9,id;q=0.8")
        .send()
        .await
        .map_err(|err| {
            if err.is_timeout() {
                "Pencarian web melebihi batas waktu 8 detik.".to_string()
            } else {
                format!("Gagal terhubung ke layanan pencarian: {}", err.without_url())
            }
        })?;

    let status = resp.status();
    if status.as_u16() == 202 || status.as_u16() == 403 || status.as_u16() == 429 {
        return Err("Layanan pencarian sedang membatasi permintaan sementara.".to_string());
    }
    if !status.is_success() {
        return Err(format!("Layanan pencarian mengembalikan HTTP {}.", status.as_u16()));
    }

    resp.text()
        .await
        .map_err(|err| format!("Gagal membaca hasil pencarian: {}", err))
}

pub async fn execute_web_search(query: &str) -> Result<String, String> {
    let encoded = percent_encode_query(query);
    let html_url = format!("https://html.duckduckgo.com/html/?q={}", encoded);

    if let Ok(body) = fetch_search_page(&html_url).await {
        let items = parse_duckduckgo_html(&body, MAX_RESULTS);
        if !items.is_empty() {
            return Ok(format_search_results(query, &items, MAX_OUTPUT_CHARS));
        }
    }

    let lite_url = format!("https://lite.duckduckgo.com/lite/?q={}", encoded);
    let lite_body = fetch_search_page(&lite_url).await?;
    let lite_items = parse_duckduckgo_lite(&lite_body, MAX_RESULTS);

    Ok(format_search_results(query, &lite_items, MAX_OUTPUT_CHARS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ddg_redirect_and_html_entities() {
        let href = "//duckduckgo.com/l/?uddg=https%3A%2F%2Fhyprland.org%2Fnews%2F&amp;rut=123";
        assert_eq!(decode_ddg_redirect_url(href), "https://hyprland.org/news/");

        let text = strip_html_and_decode_entities("<b>Hyprland &amp; Wayland</b> &#39;Guide&#39;");
        assert_eq!(text, "Hyprland & Wayland 'Guide'");
    }

    #[test]
    fn parses_duckduckgo_html_and_enforces_output_budget() {
        let sample_html = r##"
        <div class="result">
          <h2 class="result__title">
            <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fhyprland.org%2F">Hyprland <span>0.47</span> Release</a>
          </h2>
          <a class="result__snippet" href="#">Dynamic tiling <b>Wayland</b> compositor &amp; updates.</a>
        </div>
        <div class="result">
          <h2 class="result__title">
            <a rel="nofollow" class="result__a" href="https://github.com/hyprwm/Hyprland/releases">GitHub Releases</a>
          </h2>
          <a class="result__snippet" href="#">Official changelog and release notes.</a>
        </div>
        "##;

        let items = parse_duckduckgo_html(sample_html, 5);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Hyprland 0.47 Release");
        assert_eq!(items[0].url, "https://hyprland.org/");
        assert_eq!(items[0].snippet, "Dynamic tiling Wayland compositor & updates.");

        let formatted = format_search_results("hyprland release", &items, MAX_OUTPUT_CHARS);
        assert!(formatted.chars().count() <= MAX_OUTPUT_CHARS);
        assert!(formatted.contains("Hyprland 0.47 Release"));

        let long_items = vec![
            SearchResultItem {
                title: "A".repeat(700),
                url: "https://example.com/1".to_string(),
                snippet: "B".repeat(700),
            },
            SearchResultItem {
                title: "C".repeat(700),
                url: "https://example.com/2".to_string(),
                snippet: "D".repeat(700),
            },
        ];
        let capped = format_search_results("long", &long_items, MAX_OUTPUT_CHARS);
        assert!(capped.chars().count() <= MAX_OUTPUT_CHARS);
    }
}
