use ani_rss_x_sdk::{
    export_ani_plugin, EnvelopeRequest, EnvelopeResponse, HostClient, HostHttpRequest,
    RssSourceAnimeItem, RssSourceCatalog, RssSourceGroup, RssSourceItem, RssSourceSeason,
    RssSourceWeek,
};
use std::collections::{BTreeMap, HashSet};

const DEFAULT_BASE_URL: &str = "https://share.dmhy.org";
const DEFAULT_SORT_ID: &str = "2";

const SORT_OPTIONS: &[(&str, &str)] = &[
    ("2", "动画"),
    ("31", "季度全集"),
    ("0", "全部分类"),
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

    let default_sort = req
        .config
        .get("defaultSortId")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| is_valid_sort(s))
        .unwrap_or_else(|| DEFAULT_SORT_ID.to_string());

    match req.method.as_str() {
        "rss_source.list_catalog" => handle_list_catalog(&req, &base_url, &default_sort, host),
        "rss_source.list_groups" => handle_list_groups(&req, &base_url, &default_sort, host),
        other => EnvelopeResponse::err(format!("unsupported method: {other}")),
    }
}

fn is_valid_sort(sort: &str) -> bool {
    SORT_OPTIONS.iter().any(|(code, _)| *code == sort)
}

fn build_seasons(active: &str) -> Vec<RssSourceSeason> {
    SORT_OPTIONS
        .iter()
        .map(|(code, label)| RssSourceSeason {
            value: (*code).to_string(),
            label: (*label).to_string(),
            year: None,
            season: Some((*code).to_string()),
            selected: Some(*code == active),
        })
        .collect()
}

fn build_rss_url(base_url: &str, sort_id: &str, keyword: Option<&str>) -> String {
    let mut params = Vec::new();
    if !sort_id.is_empty() && sort_id != "0" {
        params.push(format!("sort_id={sort_id}"));
    }
    if let Some(kw) = keyword {
        let trimmed = kw.trim();
        if !trimmed.is_empty() {
            params.push(format!("keyword={}", url_encode(trimmed)));
        }
    }
    if params.is_empty() {
        format!("{base_url}/topics/rss/rss.xml")
    } else {
        format!("{base_url}/topics/rss/rss.xml?{}", params.join("&"))
    }
}

fn handle_list_catalog(
    req: &EnvelopeRequest,
    base_url: &str,
    default_sort: &str,
    host: &dyn HostClient,
) -> EnvelopeResponse {
    let keyword = req
        .payload
        .get("text")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");

    let sort_id = req
        .payload
        .get("season")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| is_valid_sort(s))
        .unwrap_or(default_sort);

    let url = build_rss_url(base_url, sort_id, if keyword.is_empty() { None } else { Some(keyword) });
    let xml = match fetch_text(&url, host) {
        Ok(body) => body,
        Err(err) => return EnvelopeResponse::err(err),
    };

    let entries = parse_dmhy_rss(&xml);
    let mut items = Vec::new();
    let mut seen = HashSet::new();

    for entry in &entries {
        let parsed = parse_release_title(&entry.title, &entry.author);
        let dedup = normalize_dedup_key(&parsed.anime_title);
        if dedup.is_empty() || !seen.insert(dedup) {
            continue;
        }
        let item_id = format!("{sort_id}|{}", parsed.search_query);
        let page_url = if !entry.link.is_empty() {
            Some(entry.link.clone())
        } else {
            Some(format!(
                "{base_url}/topics/list?keyword={}",
                url_encode(&parsed.search_query)
            ))
        };
        items.push(RssSourceAnimeItem {
            id: item_id,
            bgm_id: None,
            bgm_url: None,
            url: page_url,
            title: parsed.anime_title,
            cover: entry.cover.clone(),
            score: None,
            exists: None,
        });
    }

    let tab_label = if !keyword.is_empty() {
        "搜索结果".to_string()
    } else {
        SORT_OPTIONS
            .iter()
            .find(|(c, _)| *c == sort_id)
            .map(|(_, l)| format!("最新{l}"))
            .unwrap_or_else(|| "最新资源".to_string())
    };

    let total = items.len();
    let catalog = RssSourceCatalog {
        seasons: build_seasons(sort_id),
        weeks: vec![RssSourceWeek {
            week_label: tab_label,
            items,
        }],
        total_item: total,
    };
    EnvelopeResponse::ok(catalog)
}

fn handle_list_groups(
    req: &EnvelopeRequest,
    base_url: &str,
    default_sort: &str,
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

    let (sort_id, query) = match raw_id.split_once('|') {
        Some((s, q)) if is_valid_sort(s.trim()) && !q.trim().is_empty() => (s.trim(), q.trim()),
        _ => (default_sort, raw_id),
    };

    let url = build_rss_url(base_url, sort_id, Some(query));
    let xml = match fetch_text(&url, host) {
        Ok(body) => body,
        Err(err) => return EnvelopeResponse::err(err),
    };

    let entries = parse_dmhy_rss(&xml);
    let mut grouped: BTreeMap<String, Vec<DmhyEntry>> = BTreeMap::new();
    for entry in entries {
        let parsed = parse_release_title(&entry.title, &entry.author);
        let group_name = if parsed.fansub.is_empty() {
            "未分组".to_string()
        } else {
            parsed.fansub
        };
        grouped.entry(group_name).or_default().push(entry);
    }

    let mut groups = Vec::new();
    for (group_name, group_entries) in grouped {
        let rss_keyword = if group_name == "未分组" {
            query.to_string()
        } else {
            format!("{group_name} {query}")
        };
        let rss_url = build_rss_url(base_url, sort_id, Some(&rss_keyword));
        let update_day = group_entries
            .first()
            .and_then(|e| format_pub_date(&e.pub_date));

        let items = group_entries
            .into_iter()
            .take(25)
            .map(|e| RssSourceItem {
                title: e.title,
                magnet: if e.magnet.is_empty() { None } else { Some(e.magnet) },
                torrent: None,
                size: None,
                format_size: None,
                published_at: format_pub_date(&e.pub_date),
            })
            .collect();

        groups.push(RssSourceGroup {
            id: format!("{sort_id}|{group_name}|{query}"),
            name: group_name,
            rss: rss_url,
            bgm_id: None,
            bgm_url: None,
            anime_key: Some(raw_id.to_string()),
            update_day,
            items,
        });
    }

    groups.sort_by(|a, b| {
        b.items
            .len()
            .cmp(&a.items.len())
            .then_with(|| a.name.cmp(&b.name))
    });

    EnvelopeResponse::ok(groups)
}

fn fetch_text(url: &str, host: &dyn HostClient) -> Result<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert(
        "User-Agent".to_string(),
        "ANI-RSS-X/rss-dmhy-wasm/0.1.0".to_string(),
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
        return Err(format!("DMHY HTTP {} for {}", resp.status, url));
    }
    Ok(resp.body)
}

#[derive(Debug, Clone, Default)]
struct DmhyEntry {
    title: String,
    link: String,
    pub_date: String,
    author: String,
    magnet: String,
    cover: Option<String>,
}

fn parse_dmhy_rss(xml: &str) -> Vec<DmhyEntry> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<item>") {
        let after = &rest[start + "<item>".len()..];
        let Some(end) = after.find("</item>") else {
            break;
        };
        let block = &after[..end];
        let title = extract_tag(block, "title").unwrap_or_default();
        if !title.is_empty() {
            let desc = extract_tag(block, "description").unwrap_or_default();
            out.push(DmhyEntry {
                title,
                link: extract_tag(block, "link").unwrap_or_default(),
                pub_date: extract_tag(block, "pubDate").unwrap_or_default(),
                author: extract_tag(block, "author").unwrap_or_default(),
                magnet: extract_enclosure_url(block).unwrap_or_default(),
                cover: extract_first_img_src(&desc),
            });
        }
        rest = &after[end + "</item>".len()..];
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

fn extract_enclosure_url(block: &str) -> Option<String> {
    let idx = block.find("<enclosure")?;
    let tail = &block[idx..];
    let end = tail.find('>')?;
    let tag_slice = &tail[..end];
    let attr = tag_slice.find("url=\"")?;
    let after_val = &tag_slice[attr + 5..];
    let quote_end = after_val.find('"')?;
    Some(decode_xml_entities(&after_val[..quote_end]))
}

fn extract_first_img_src(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(idx) = rest.find("<img") {
        let tail = &rest[idx..];
        let Some(end) = tail.find('>') else {
            break;
        };
        let tag_slice = &tail[..end];
        if let Some(src_pos) = tag_slice.find("src=\"") {
            let after = &tag_slice[src_pos + 5..];
            if let Some(q) = after.find('"') {
                let candidate = decode_xml_entities(&after[..q]).trim().to_string();
                if candidate.starts_with("https://") || candidate.starts_with("http://") {
                    return Some(candidate);
                }
            }
        }
        rest = &tail[end + 1..];
    }
    None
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

fn parse_release_title(raw: &str, author: &str) -> ParsedTitle {
    let mut s = raw.trim();
    let mut fansub = String::new();

    if let Some((group, rem)) = strip_leading_bracket(s, '[', ']')
        .or_else(|| strip_leading_bracket(s, '【', '】'))
    {
        fansub = group.trim().to_string();
        s = rem.trim();
    }

    while let Some(rem) = strip_leading_star_tag(s) {
        s = rem.trim();
    }

    let mut core = if let Some((inner, _)) =
        strip_leading_bracket(s, '[', ']').or_else(|| strip_leading_bracket(s, '【', '】'))
    {
        inner.trim().to_string()
    } else {
        strip_episode_and_tech_suffix(s)
    };

    if fansub.is_empty() && !author.trim().is_empty() {
        fansub = author.trim().to_string();
    }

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

    if let Some((left, _)) = core.split_once('「') {
        let l = left.trim();
        if l.chars().count() >= 3 && has_cjk(l) {
            core = l.to_string();
        }
    }

    let anime_title = core.trim().trim_matches('-').trim().to_string();
    let final_title = if anime_title.is_empty() {
        raw.trim().to_string()
    } else {
        anime_title
    };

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
    let bytes = s.as_bytes();
    for i in 0..bytes.len().saturating_sub(3) {
        if &bytes[i..i + 3] == b" - " {
            let after = s[i + 3..].trim_start();
            if after.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
                || after.starts_with("EP")
                || after.starts_with("Ep")
                || after.starts_with("OVA")
            {
                cut = cut.min(i);
                break;
            }
        }
    }
    for (idx, _) in s.match_indices(' ') {
        let token = s[idx + 1..].split_whitespace().next().unwrap_or("");
        if is_season_episode_token(token) {
            cut = cut.min(idx);
            break;
        }
    }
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

fn build_search_query(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '[' | ']' | '【' | '】' | '(' | ')' | '（' | '）' | '"' => ' ',
            _ => c,
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() > 40 {
        chars[..40].iter().collect::<String>().trim().to_string()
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
            _ => return None,
        };
        let year = parts[3];
        let hms = parts[4].get(0..8).unwrap_or(parts[4]);
        return Some(format!("{year}-{month:02}-{day:02} {hms}"));
    }
    None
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

    const SAMPLE_DMHY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0">
<channel>
  <title><![CDATA[動漫花園資源網]]></title>
  <item>
    <title><![CDATA[亂世千金倪亞．利斯頓「凶乱令嬢ニア・リストン」Nia Liston S01E12 1080p 多國字幕]]></title>
    <link>http://share.dmhy.org/topics/view/733211.html</link>
    <pubDate>Tue, 22 Dec 2026 21:40:33 +0800</pubDate>
    <description><![CDATA[<p><img src="https://files.seeusercontent.com/poster.jpg" width="960" /></p>]]></description>
    <enclosure url="magnet:?xt=urn:btih:YJC5LNKPBANARI5GZDI4ADPPTGUVBJ32&amp;dn=test" length="1" type="application/x-bittorrent" />
    <author><![CDATA[YAYOI]]></author>
  </item>
  <item>
    <title><![CDATA[[LoliHouse] 龙珠超：比鲁斯 / Dragon Ball Super: Beerus - 11 [WebRip 1080p][简繁内封字幕]]]></title>
    <link>http://share.dmhy.org/topics/view/733210.html</link>
    <pubDate>Tue, 22 Dec 2026 21:31:09 +0800</pubDate>
    <description><![CDATA[<p>no image</p>]]></description>
    <enclosure url="magnet:?xt=urn:btih:ABC1234567890&amp;dn=dbs" length="1" type="application/x-bittorrent" />
    <author><![CDATA[LoliHouse]]></author>
  </item>
</channel>
</rss>"#;

    #[test]
    fn parses_dmhy_catalog_with_cover_and_author_fallback() {
        let host = MockHost {
            xml: SAMPLE_DMHY.to_string(),
        };
        let req = EnvelopeRequest {
            abi: 1,
            request_id: "d1".to_string(),
            method: "rss_source.list_catalog".to_string(),
            config: BTreeMap::new(),
            payload: BTreeMap::new(),
        };
        let resp = handle_request(req, &host);
        assert!(resp.ok, "err={:?}", resp.error);
        let catalog: RssSourceCatalog = serde_json::from_value(resp.data.unwrap()).unwrap();
        assert_eq!(catalog.seasons.len(), 3);
        assert_eq!(catalog.total_item, 2);
        assert_eq!(catalog.weeks[0].items[0].title, "亂世千金倪亞．利斯頓");
        assert_eq!(
            catalog.weeks[0].items[0].cover.as_deref(),
            Some("https://files.seeusercontent.com/poster.jpg")
        );
    }

    #[test]
    fn lists_dmhy_groups_with_magnet_and_norm_datetime() {
        let host = MockHost {
            xml: SAMPLE_DMHY.to_string(),
        };
        let mut payload = BTreeMap::new();
        payload.insert("id".to_string(), json!("2|龙珠超：比鲁斯"));
        let req = EnvelopeRequest {
            abi: 1,
            request_id: "d2".to_string(),
            method: "rss_source.list_groups".to_string(),
            config: BTreeMap::new(),
            payload,
        };
        let resp = handle_request(req, &host);
        assert!(resp.ok, "err={:?}", resp.error);
        let groups: Vec<RssSourceGroup> = serde_json::from_value(resp.data.unwrap()).unwrap();
        let lh = groups.iter().find(|g| g.name == "LoliHouse").unwrap();
        assert!(lh.rss.starts_with("https://share.dmhy.org/topics/rss/rss.xml?sort_id=2&keyword=LoliHouse+"));
        assert_eq!(lh.items[0].magnet.as_deref(), Some("magnet:?xt=urn:btih:ABC1234567890&dn=dbs"));
        assert_eq!(lh.items[0].published_at.as_deref(), Some("2026-12-22 21:31:09"));
    }
}
