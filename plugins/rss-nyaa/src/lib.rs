use ani_rss_x_sdk::{
    export_ani_plugin, EnvelopeRequest, EnvelopeResponse, HostClient, HostHttpRequest,
    RssSourceAnimeItem, RssSourceCatalog, RssSourceGroup, RssSourceItem, RssSourceSeason,
    RssSourceWeek,
};
use std::collections::{BTreeMap, HashSet};

const DEFAULT_BASE_URL: &str = "https://nyaa.si";
const DEFAULT_CATEGORY: &str = "1_3";

const CATEGORIES: &[(&str, &str)] = &[
    ("1_3", "中文 / 非英语"),
    ("1_0", "全部动画"),
    ("1_2", "英语字幕"),
    ("1_4", "生肉 Raw"),
];

export_ani_plugin!(handle_request);

pub fn handle_request(req: EnvelopeRequest, host: &dyn HostClient) -> EnvelopeResponse {
    let base_url = req
        .config
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());

    let default_cat = req
        .config
        .get("defaultCategory")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| is_valid_category(s))
        .unwrap_or_else(|| DEFAULT_CATEGORY.to_string());

    match req.method.as_str() {
        "rss_source.list_catalog" => handle_list_catalog(&req, &base_url, &default_cat, host),
        "rss_source.list_groups" => handle_list_groups(&req, &base_url, &default_cat, host),
        other => EnvelopeResponse::err(format!("unsupported method: {other}")),
    }
}

fn is_valid_category(cat: &str) -> bool {
    CATEGORIES.iter().any(|(code, _)| *code == cat)
}

fn build_seasons(active_cat: &str) -> Vec<RssSourceSeason> {
    CATEGORIES
        .iter()
        .map(|(code, label)| RssSourceSeason {
            value: (*code).to_string(),
            label: (*label).to_string(),
            year: None,
            season: Some((*code).to_string()),
            selected: Some(*code == active_cat),
        })
        .collect()
}

fn handle_list_catalog(
    req: &EnvelopeRequest,
    base_url: &str,
    default_cat: &str,
    host: &dyn HostClient,
) -> EnvelopeResponse {
    let keyword = req
        .payload
        .get("text")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");

    let selected_cat = req
        .payload
        .get("season")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| is_valid_category(s))
        .unwrap_or(default_cat);

    let url = if keyword.is_empty() {
        format!("{base_url}/?page=rss&c={selected_cat}")
    } else {
        // 搜索时若未显式切分类，放宽到全部动画 1_0 提高中文/英文番名命中率
        let search_cat = req
            .payload
            .get("season")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| is_valid_category(s))
            .unwrap_or("1_0");
        format!(
            "{base_url}/?page=rss&c={search_cat}&q={}",
            url_encode(keyword)
        )
    };

    let effective_cat = if !keyword.is_empty()
        && !req
            .payload
            .get("season")
            .and_then(|v| v.as_str())
            .map(|s| is_valid_category(s.trim()))
            .unwrap_or(false)
    {
        "1_0"
    } else {
        selected_cat
    };

    let xml = match fetch_text(&url, host) {
        Ok(body) => body,
        Err(err) => return EnvelopeResponse::err(err),
    };

    let entries = parse_nyaa_rss(&xml);
    let mut all_items = Vec::new();
    let mut cjk_items = Vec::new();
    let mut seen_keys = HashSet::new();

    for entry in &entries {
        let parsed = parse_release_title(&entry.title);
        let dedup_key = normalize_dedup_key(&parsed.anime_title);
        if dedup_key.is_empty() || !seen_keys.insert(dedup_key) {
            continue;
        }
        let query_term = parsed.search_query;
        let item_id = format!("{effective_cat}|{query_term}");
        let item = RssSourceAnimeItem {
            id: item_id,
            bgm_id: None,
            bgm_url: None,
            url: Some(format!(
                "{base_url}/?f=0&c={effective_cat}&q={}",
                url_encode(&query_term)
            )),
            title: parsed.anime_title.clone(),
            cover: None,
            score: None,
            exists: None,
        };
        if has_cjk(&parsed.anime_title) || has_cjk(&parsed.fansub) {
            cjk_items.push(item.clone());
        }
        all_items.push(item);
    }

    let mut weeks = Vec::new();
    if !keyword.is_empty() {
        weeks.push(RssSourceWeek {
            week_label: "搜索结果".to_string(),
            items: all_items.clone(),
        });
    } else {
        if !cjk_items.is_empty() && (effective_cat == "1_3" || effective_cat == "1_0") {
            weeks.push(RssSourceWeek {
                week_label: "中文热门".to_string(),
                items: cjk_items,
            });
        }
        weeks.push(RssSourceWeek {
            week_label: "全部最新".to_string(),
            items: all_items.clone(),
        });
    }

    let catalog = RssSourceCatalog {
        seasons: build_seasons(effective_cat),
        weeks,
        total_item: all_items.len(),
    };
    EnvelopeResponse::ok(catalog)
}

fn handle_list_groups(
    req: &EnvelopeRequest,
    base_url: &str,
    default_cat: &str,
    host: &dyn HostClient,
) -> EnvelopeResponse {
    let raw_id = req
        .payload
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if raw_id.is_empty() {
        return EnvelopeResponse::err("id is required");
    }

    let (cat, query) = match raw_id.split_once('|') {
        Some((c, q)) if is_valid_category(c.trim()) && !q.trim().is_empty() => {
            (c.trim(), q.trim())
        }
        _ => (default_cat, raw_id),
    };

    let url = format!("{base_url}/?page=rss&c={cat}&q={}", url_encode(query));
    let xml = match fetch_text(&url, host) {
        Ok(body) => body,
        Err(err) => return EnvelopeResponse::err(err),
    };

    let entries = parse_nyaa_rss(&xml);
    let mut grouped: BTreeMap<String, Vec<NyaaEntry>> = BTreeMap::new();
    for entry in entries {
        let parsed = parse_release_title(&entry.title);
        let group_name = if parsed.fansub.is_empty() {
            "未分组".to_string()
        } else {
            parsed.fansub
        };
        grouped.entry(group_name).or_default().push(entry);
    }

    let mut result = Vec::new();
    for (group_name, group_entries) in grouped {
        let rss_query = if group_name == "未分组" {
            query.to_string()
        } else {
            format!("{group_name} {query}")
        };
        let rss_url = format!("{base_url}/?page=rss&c={cat}&q={}", url_encode(&rss_query));
        let update_day = group_entries
            .first()
            .and_then(|e| format_pub_date(&e.pub_date));

        let items = group_entries
            .into_iter()
            .take(25)
            .map(|e| {
                let magnet = if !e.info_hash.is_empty() {
                    Some(format!(
                        "magnet:?xt=urn:btih:{}&dn={}",
                        e.info_hash,
                        url_encode(&e.title)
                    ))
                } else {
                    None
                };
                let size_bytes = parse_size_to_bytes(&e.size);
                RssSourceItem {
                    title: e.title,
                    magnet,
                    torrent: if e.link.is_empty() { None } else { Some(e.link) },
                    size: size_bytes,
                    format_size: if e.size.is_empty() { None } else { Some(e.size) },
                    published_at: format_pub_date(&e.pub_date),
                }
            })
            .collect();

        result.push(RssSourceGroup {
            id: format!("{cat}|{group_name}|{query}"),
            name: group_name,
            rss: rss_url,
            bgm_id: None,
            bgm_url: None,
            anime_key: Some(raw_id.to_string()),
            update_day,
            items,
        });
    }

    // 优先将条目数多且含中文标签的字幕组排前
    result.sort_by(|a, b| {
        b.items
            .len()
            .cmp(&a.items.len())
            .then_with(|| a.name.cmp(&b.name))
    });

    EnvelopeResponse::ok(result)
}

fn fetch_text(url: &str, host: &dyn HostClient) -> Result<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert(
        "User-Agent".to_string(),
        "ANI-RSS-X/rss-nyaa-wasm/0.1.0".to_string(),
    );
    headers.insert(
        "Accept".to_string(),
        "application/rss+xml, application/xml, text/xml;q=0.9, */*;q=0.8".to_string(),
    );
    let resp = host.http_fetch(&HostHttpRequest {
        method: "GET".to_string(),
        url: url.to_string(),
        headers,
        body: None,
        timeout_ms: Some(20_000),
    })?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("Nyaa HTTP {} for {}", resp.status, url));
    }
    Ok(resp.body)
}

#[derive(Debug, Clone, Default)]
struct NyaaEntry {
    title: String,
    link: String,
    pub_date: String,
    info_hash: String,
    size: String,
}

fn parse_nyaa_rss(xml: &str) -> Vec<NyaaEntry> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<item>") {
        let after_start = &rest[start + "<item>".len()..];
        let Some(end) = after_start.find("</item>") else {
            break;
        };
        let block = &after_start[..end];
        let title = extract_tag(block, "title").unwrap_or_default();
        if !title.is_empty() {
            out.push(NyaaEntry {
                title,
                link: extract_tag(block, "link").unwrap_or_default(),
                pub_date: extract_tag(block, "pubDate").unwrap_or_default(),
                info_hash: extract_tag(block, "nyaa:infoHash").unwrap_or_default(),
                size: extract_tag(block, "nyaa:size").unwrap_or_default(),
            });
        }
        rest = &after_start[end + "</item>".len()..];
    }
    out
}

fn extract_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let open_attr = format!("<{tag} ");
    let close = format!("</{tag}>");

    let start_pos = if let Some(idx) = block.find(&open) {
        idx + open.len()
    } else if let Some(idx) = block.find(&open_attr) {
        let after = &block[idx..];
        let gt = after.find('>')?;
        idx + gt + 1
    } else {
        return None;
    };

    let after_open = &block[start_pos..];
    let end_pos = after_open.find(&close)?;
    let raw = after_open[..end_pos].trim();
    let stripped = if raw.starts_with("<![CDATA[") && raw.ends_with("]]>") {
        &raw[9..raw.len() - 3]
    } else {
        raw
    };
    Some(decode_xml_entities(stripped).trim().to_string())
}

fn decode_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp + 1..];
        if let Some(semi) = tail.find(';') {
            let entity = &tail[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &tail[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = tail;
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone)]
struct ParsedTitle {
    fansub: String,
    anime_title: String,
    search_query: String,
}

fn parse_release_title(raw: &str) -> ParsedTitle {
    let mut s = raw.trim();
    let mut fansub = String::new();

    // 1. 提取前导字幕组标签 [Fansub] 或 【Fansub】
    if let Some((group, rem)) = strip_leading_bracket(s, '[', ']')
        .or_else(|| strip_leading_bracket(s, '【', '】'))
    {
        fansub = group.trim().to_string();
        s = rem.trim();
    }

    // 2. 去掉紧随其后的季节宣传标签，如 ★10月新番★ 或 ★2026年10月新番★
    while let Some(rem) = strip_leading_star_tag(s) {
        s = rem.trim();
    }

    // 3. 若主标题被方括号包裹（如 【喵萌奶茶屋】★10月新番★[乱马 1/2 / Ranma][36][1080p]）
    let mut core = if let Some((inner, _)) =
        strip_leading_bracket(s, '[', ']').or_else(|| strip_leading_bracket(s, '【', '】'))
    {
        inner.trim().to_string()
    } else {
        // 去掉尾部 -GroupName（当未匹配到前导字幕组时同时作为字幕组名）
        let trimmed = strip_episode_and_tech_suffix(s);
        if fansub.is_empty() {
            if let Some(g) = extract_trailing_release_group(s) {
                fansub = g;
            }
        }
        trimmed
    };

    // 4. 处理双语斜杠，优先保留中文标题作展示，搜索词保持精简
    if let Some((left, right)) = core.split_once(" / ") {
        let l = left.trim();
        let r = right.trim();
        if has_cjk(l) && !l.is_empty() {
            core = l.to_string();
        } else if has_cjk(r) && !r.is_empty() {
            core = r.to_string();
        } else if !l.is_empty() {
            core = l.to_string();
        }
    }

    // 去掉多余括号/竖线后缀
    if let Some((left, _)) = core.split_once(" | ") {
        let l = left.trim();
        if !l.is_empty() {
            core = l.to_string();
        }
    }

    let anime_title = core.trim().trim_matches('-').trim().to_string();
    let final_title = if anime_title.is_empty() {
        raw.trim().to_string()
    } else {
        anime_title
    };

    // 构造 Nyaa 友好搜索词（过长标题截断至前 48 字符避免搜索过严）
    let search_query = build_search_query(&final_title);

    ParsedTitle {
        fansub,
        anime_title: final_title,
        search_query,
    }
}

fn strip_leading_bracket(s: &str, open: char, close: char) -> Option<(&str, &str)> {
    let rest = s.strip_prefix(open)?;
    let end = rest.find(close)?;
    let inner = &rest[..end];
    let after = &rest[end + close.len_utf8()..];
    if inner.trim().is_empty() {
        return None;
    }
    Some((inner, after))
}

fn strip_leading_star_tag(s: &str) -> Option<&str> {
    let rest = s.strip_prefix('★')?;
    let end = rest.find('★')?;
    Some(&rest[end + '★'.len_utf8()..])
}

fn strip_episode_and_tech_suffix(s: &str) -> String {
    let mut cut = s.len();

    // 匹配 " - 01" / " - 12v2" / " - 01-12" 等经典集数分隔
    let bytes = s.as_bytes();
    for i in 0..bytes.len().saturating_sub(3) {
        if &bytes[i..i + 3] == b" - " {
            let after = s[i + 3..].trim_start();
            if after.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
                || after.starts_with("EP")
                || after.starts_with("Ep")
                || after.starts_with("OVA")
                || after.starts_with("SP")
            {
                cut = cut.min(i);
                break;
            }
        }
    }

    // 匹配 S01E12 / S2E04
    for (idx, _) in s.match_indices(' ') {
        let token = s[idx + 1..].split_whitespace().next().unwrap_or("");
        if is_season_episode_token(token) {
            cut = cut.min(idx);
            break;
        }
    }

    // 匹配首个 "[" 或 "【" 起始的画质/集数标签
    if let Some(idx) = s[..cut].find('[') {
        if idx > 2 {
            cut = cut.min(idx);
        }
    }
    if let Some(idx) = s[..cut].find('【') {
        if idx > 2 {
            cut = cut.min(idx);
        }
    }

    s[..cut].trim().to_string()
}

fn is_season_episode_token(token: &str) -> bool {
    let b = token.as_bytes();
    if b.len() < 4 || !(b[0] == b'S' || b[0] == b's') {
        return false;
    }
    let mut i = 1;
    let start_s = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == start_s || i >= b.len() || !(b[i] == b'E' || b[i] == b'e') {
        return false;
    }
    i += 1;
    let start_e = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i > start_e
}

fn extract_trailing_release_group(s: &str) -> Option<String> {
    let head = s.split(" (").next().unwrap_or(s).trim();
    let head = head
        .trim_end_matches(".mkv")
        .trim_end_matches(".mp4");
    let last_token = head.split_whitespace().last()?;
    let trimmed = last_token
        .strip_prefix("WEB-DL-")
        .or_else(|| last_token.strip_prefix("Blu-Ray-"))
        .unwrap_or(last_token);
    let candidate = if trimmed.len() < last_token.len() {
        trimmed
    } else {
        let dash = trimmed.find('-')?;
        &trimmed[dash + 1..]
    }
    .trim();
    if !candidate.is_empty()
        && candidate.len() <= 32
        && !candidate.contains(' ')
        && candidate.chars().any(|c| c.is_ascii_alphabetic())
    {
        Some(candidate.to_string())
    } else {
        None
    }
}

fn build_search_query(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '[' | ']' | '【' | '】' | '(' | ')' | '（' | '）' | '"' => ' ',
            _ => c,
        })
        .collect();
    let collapsed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() > 48 {
        chars[..48].iter().collect::<String>().trim().to_string()
    } else {
        collapsed
    }
}

fn normalize_dedup_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{4E00}'..='\u{9FFF}').contains(&c)
            || ('\u{3400}'..='\u{4DBF}').contains(&c)
            || ('\u{3040}'..='\u{30FF}').contains(&c)
    })
}

fn format_pub_date(raw: &str) -> Option<String> {
    // 输入如: "Tue, 22 Sep 2026 07:14:43 -0000" -> "2026-09-22 07:14"
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() >= 5 {
        let day = parts[1].parse::<u32>().ok()?;
        let month = match parts[2] {
            "Jan" => 1,
            "Feb" => 2,
            "Mar" => 3,
            "Apr" => 4,
            "May" => 5,
            "Jun" => 6,
            "Jul" => 7,
            "Aug" => 8,
            "Sep" => 9,
            "Oct" => 10,
            "Nov" => 11,
            "Dec" => 12,
            _ => return Some(raw.to_string()),
        };
        let year = parts[3];
        let hms = parts[4].get(0..8).unwrap_or(parts[4]);
        return Some(format!("{year}-{month:02}-{day:02} {hms}"));
    }
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw.trim().to_string())
    }
}

fn parse_size_to_bytes(size: &str) -> Option<i64> {
    let mut parts = size.split_whitespace();
    let num = parts.next()?.parse::<f64>().ok()?;
    let unit = parts.next()?.to_ascii_lowercase();
    let mult = match unit.as_str() {
        "b" | "bytes" => 1.0,
        "kib" | "kb" => 1024.0,
        "mib" | "mb" => 1024.0 * 1024.0,
        "gib" | "gb" => 1024.0 * 1024.0 * 1024.0,
        "tib" | "tb" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((num * mult) as i64)
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            other => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{other:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ani_rss_x_sdk::HostHttpResponse;
    use serde_json::json;

    struct MockHost {
        xml: String,
    }

    impl HostClient for MockHost {
        fn log(&self, _level: &str, _message: &str) {}
        fn http_fetch(&self, _req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
            Ok(HostHttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: self.xml.clone(),
            })
        }
        fn kv_get(&self, _key: &str) -> Option<String> {
            None
        }
        fn kv_set(&self, _key: &str, _value: Option<&str>) {}
    }

    const SAMPLE_RSS: &str = r#"<rss xmlns:nyaa="https://nyaa.si/xmlns/nyaa" version="2.0">
<channel>
  <title>Nyaa - Home</title>
  <item>
    <title>[LoliHouse] 龙珠超：比鲁斯 / Dragon Ball Super: Beerus - 11 [WebRip 1080p HEVC-10bit AAC][简繁内封字幕]</title>
    <link>https://nyaa.si/download/2164855.torrent</link>
    <pubDate>Tue, 22 Sep 2026 07:14:43 -0000</pubDate>
    <nyaa:infoHash>7c14949fe5b4ebcbbe2c92a613d97342153e1de8</nyaa:infoHash>
    <nyaa:size>473.6 MiB</nyaa:size>
  </item>
  <item>
    <title>[ANi] 冷淡的佐藤同學只對我撒嬌 - 12 [1080P][Baha][WEB-DL][CHT][MP4]</title>
    <link>https://nyaa.si/download/2164856.torrent</link>
    <pubDate>Tue, 22 Sep 2026 08:00:00 -0000</pubDate>
    <nyaa:infoHash>e63e269f98ecdbbe7a920c7a7802a92185efa605</nyaa:infoHash>
    <nyaa:size>512.0 MiB</nyaa:size>
  </item>
  <item>
    <title>【喵萌奶茶屋】★10月新番★[乱马 1/2 2024年版 / Ranma ½][36][1080p][简日双语]</title>
    <link>https://nyaa.si/download/2164857.torrent</link>
    <pubDate>Tue, 22 Sep 2026 09:00:00 -0000</pubDate>
    <nyaa:infoHash>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</nyaa:infoHash>
    <nyaa:size>1.2 GiB</nyaa:size>
  </item>
  <item>
    <title>The Cold Sato san Is Only Sweet to Me S01E12 SUBFRENCH 1080p CR WEB-DL-Tsundere-Raws (VOSTFR)</title>
    <link>https://nyaa.si/download/2164858.torrent</link>
    <pubDate>Tue, 22 Sep 2026 10:00:00 -0000</pubDate>
    <nyaa:infoHash>bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</nyaa:infoHash>
    <nyaa:size>650.0 MiB</nyaa:size>
  </item>
</channel>
</rss>"#;

    #[test]
    fn parses_cjk_and_western_titles() {
        let p1 = parse_release_title("[LoliHouse] 龙珠超：比鲁斯 / Dragon Ball Super - 11 [1080p]");
        assert_eq!(p1.fansub, "LoliHouse");
        assert_eq!(p1.anime_title, "龙珠超：比鲁斯");

        let p2 = parse_release_title("【喵萌奶茶屋】★10月新番★[乱马 1/2 2024年版 / Ranma ½][36][1080p]");
        assert_eq!(p2.fansub, "喵萌奶茶屋");
        assert_eq!(p2.anime_title, "乱马 1/2 2024年版");

        let p3 = parse_release_title("The Cold Sato san S01E12 SUBFRENCH 1080p-Tsundere-Raws (VOSTFR)");
        assert_eq!(p3.fansub, "Tsundere-Raws");
        assert_eq!(p3.anime_title, "The Cold Sato san");
    }

    #[test]
    fn lists_catalog_with_cjk_priority_and_categories() {
        let host = MockHost {
            xml: SAMPLE_RSS.to_string(),
        };
        let req = EnvelopeRequest {
            abi: 1,
            request_id: "r1".to_string(),
            method: "rss_source.list_catalog".to_string(),
            config: BTreeMap::new(),
            payload: BTreeMap::new(),
        };
        let resp = handle_request(req, &host);
        assert!(resp.ok, "unexpected error: {:?}", resp.error);
        let catalog: RssSourceCatalog = serde_json::from_value(resp.data.unwrap()).unwrap();
        assert_eq!(catalog.seasons.len(), 4);
        assert_eq!(catalog.weeks.len(), 2);
        assert_eq!(catalog.weeks[0].week_label, "中文热门");
        assert_eq!(catalog.weeks[0].items.len(), 3);
        assert_eq!(catalog.weeks[1].week_label, "全部最新");
        assert_eq!(catalog.total_item, 4);
    }

    #[test]
    fn lists_groups_with_dedicated_rss_and_magnet() {
        let host = MockHost {
            xml: SAMPLE_RSS.to_string(),
        };
        let mut payload = BTreeMap::new();
        payload.insert("id".to_string(), json!("1_3|龙珠超：比鲁斯"));
        let req = EnvelopeRequest {
            abi: 1,
            request_id: "r2".to_string(),
            method: "rss_source.list_groups".to_string(),
            config: BTreeMap::new(),
            payload,
        };
        let resp = handle_request(req, &host);
        assert!(resp.ok, "unexpected error: {:?}", resp.error);
        let groups: Vec<RssSourceGroup> = serde_json::from_value(resp.data.unwrap()).unwrap();
        let lolihouse = groups.iter().find(|g| g.name == "LoliHouse").unwrap();
        assert!(lolihouse.rss.starts_with("https://nyaa.si/?page=rss&c=1_3&q=LoliHouse+"));
        assert_eq!(lolihouse.items.len(), 1);
        assert!(lolihouse.items[0].magnet.as_deref().unwrap().contains("7c14949fe5b4ebcbbe2c92a613d97342153e1de8"));
        assert_eq!(lolihouse.items[0].published_at.as_deref(), Some("2026-09-22 07:14:43"));
    }
}
