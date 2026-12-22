use ani_rss_x_sdk::{
    export_ani_plugin, EnvelopeRequest, EnvelopeResponse, HostClient, HostHttpRequest,
    RssSourceAnimeItem, RssSourceCatalog, RssSourceGroup, RssSourceItem, RssSourceWeek,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

const DEFAULT_BASE_URL: &str = "https://bangumi.moe";
const WEEK_LABELS: [&str; 7] = [
    "星期日",
    "星期一",
    "星期二",
    "星期三",
    "星期四",
    "星期五",
    "星期六",
];

#[derive(Debug, Deserialize)]
struct MoeBangumi {
    #[serde(default)]
    name: String,
    #[serde(rename = "showOn", default)]
    show_on: i32,
    #[serde(default)]
    tag_id: String,
    #[serde(default)]
    cover: String,
    #[serde(default)]
    icon: String,
}

#[derive(Debug, Deserialize)]
struct MoeTag {
    #[serde(rename = "_id", default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    tag_type: String,
    #[serde(default)]
    locale: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct MoeTagSearchResp {
    #[serde(default)]
    tag: Vec<MoeTag>,
}

#[derive(Debug, Deserialize)]
struct MoeTorrentSearchResp {
    #[serde(default)]
    torrents: Vec<MoeTorrent>,
}

#[derive(Debug, Deserialize)]
struct MoeTorrent {
    #[serde(rename = "_id", default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    team_id: Option<String>,
    #[serde(default)]
    magnet: Option<String>,
    #[serde(default)]
    size: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MoeTeam {
    #[serde(rename = "_id", default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    tag_id: String,
}

pub fn handle(req: EnvelopeRequest, host: &dyn HostClient) -> EnvelopeResponse {
    let base_url = req
        .config
        .get("baseUrl")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_BASE_URL)
        .trim_end_matches("/")
        .to_string();

    match req.method.as_str() {
        "rss_source.list_catalog" => match list_catalog(&base_url, &req.payload, host) {
            Ok(catalog) => EnvelopeResponse::ok(catalog),
            Err(e) => EnvelopeResponse::err(e),
        },
        "rss_source.list_groups" => match list_groups(&base_url, &req.payload, host) {
            Ok(groups) => EnvelopeResponse::ok(groups),
            Err(e) => EnvelopeResponse::err(e),
        },
        other => EnvelopeResponse::err(format!("unsupported method: {other}")),
    }
}

export_ani_plugin!(handle);

fn list_catalog(
    base_url: &str,
    payload: &BTreeMap<String, Value>,
    host: &dyn HostClient,
) -> Result<RssSourceCatalog, String> {
    let keyword = payload
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");

    if !keyword.is_empty() {
        return search_catalog(base_url, keyword, host);
    }

    host.log("INFO", "fetching current season catalog from bangumi.moe");
    let resp = http_get(host, &format!("{base_url}/api/bangumi/current"))?;
    let bangumis: Vec<MoeBangumi> =
        serde_json::from_str(&resp).map_err(|e| format!("parse /api/bangumi/current error: {e}"))?;

    // Batch fetch localized tag titles (zh_cn / zh_tw preferred)
    let tag_ids: Vec<String> = bangumis
        .iter()
        .filter(|b| !b.tag_id.is_empty())
        .map(|b| b.tag_id.clone())
        .collect();
    let tag_titles = fetch_tag_titles(base_url, &tag_ids, host).unwrap_or_default();

    let mut week_buckets: Vec<Vec<RssSourceAnimeItem>> = (0..7).map(|_| Vec::new()).collect();
    let mut total = 0usize;

    for b in bangumis {
        if b.tag_id.is_empty() {
            continue;
        }
        let title = tag_titles
            .get(&b.tag_id)
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| b.name.clone());
        let cover_path = if !b.cover.is_empty() { &b.cover } else { &b.icon };
        let cover = if cover_path.is_empty() {
            None
        } else if cover_path.starts_with("http://") || cover_path.starts_with("https://") {
            Some(cover_path.to_string())
        } else {
            Some(format!("{base_url}/{}", cover_path.trim_start_matches("/")))
        };

        let item = RssSourceAnimeItem {
            id: b.tag_id.clone(),
            bgm_id: None,
            bgm_url: None,
            url: Some(format!("{base_url}/tag/{}", b.tag_id)),
            title,
            cover,
            score: None,
            exists: None,
        };
        let idx = if (0..7).contains(&b.show_on) {
            b.show_on as usize
        } else {
            0
        };
        week_buckets[idx].push(item);
        total += 1;
    }

    let weeks = WEEK_LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| RssSourceWeek {
            week_label: (*label).to_string(),
            items: std::mem::take(&mut week_buckets[i]),
        })
        .collect();

    Ok(RssSourceCatalog {
        seasons: Vec::new(),
        weeks,
        total_item: total,
    })
}

fn search_catalog(
    base_url: &str,
    keyword: &str,
    host: &dyn HostClient,
) -> Result<RssSourceCatalog, String> {
    host.log("INFO", &format!("searching bangumi.moe tags for {keyword}"));
    let body = json!({
        "name": keyword,
        "keywords": true,
        "multi": true
    })
    .to_string();
    let resp = http_post_json(host, &format!("{base_url}/api/tag/search"), &body)?;
    let parsed: MoeTagSearchResp =
        serde_json::from_str(&resp).map_err(|e| format!("parse /api/tag/search error: {e}"))?;

    let items: Vec<RssSourceAnimeItem> = parsed
        .tag
        .into_iter()
        .filter(|t| t.tag_type == "bangumi" && !t.id.is_empty())
        .map(|t| {
            let title = pick_localized_title(&t);
            RssSourceAnimeItem {
                id: t.id.clone(),
                bgm_id: None,
                bgm_url: None,
                url: Some(format!("{base_url}/tag/{}", t.id)),
                title,
                cover: None,
                score: None,
                exists: None,
            }
        })
        .collect();

    let total = items.len();
    Ok(RssSourceCatalog {
        seasons: Vec::new(),
        weeks: vec![RssSourceWeek {
            week_label: "搜索结果".to_string(),
            items,
        }],
        total_item: total,
    })
}

fn list_groups(
    base_url: &str,
    payload: &BTreeMap<String, Value>,
    host: &dyn HostClient,
) -> Result<Vec<RssSourceGroup>, String> {
    let bangumi_tag_id = payload
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if bangumi_tag_id.is_empty() {
        return Err("missing required payload.id (bangumi tag_id)".to_string());
    }

    let body = json!({
        "tag_id": [bangumi_tag_id],
        "p": 1
    })
    .to_string();
    let resp = http_post_json(host, &format!("{base_url}/api/torrent/search"), &body)?;
    let parsed: MoeTorrentSearchResp =
        serde_json::from_str(&resp).map_err(|e| format!("parse /api/torrent/search error: {e}"))?;

    let mut team_id_set: HashSet<String> = HashSet::new();
    for t in &parsed.torrents {
        if let Some(tid) = t.team_id.as_deref().filter(|s| !s.is_empty()) {
            team_id_set.insert(tid.to_string());
        }
    }

    let team_ids: Vec<String> = team_id_set.into_iter().collect();
    let teams = fetch_teams(base_url, &team_ids, host).unwrap_or_default();

    // Group torrents by team_id (preserving order of first appearance)
    let mut group_order: Vec<String> = Vec::new();
    let mut items_by_group: HashMap<String, Vec<RssSourceItem>> = HashMap::new();

    for t in parsed.torrents {
        let key = t
            .team_id
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "__ungrouped__".to_string());
        if !items_by_group.contains_key(&key) {
            group_order.push(key.clone());
        }
        let torrent_url = if !t.id.is_empty() {
            Some(format!("{base_url}/download/torrent/{}/{}.torrent", t.id, t.id))
        } else {
            None
        };
        items_by_group.entry(key).or_default().push(RssSourceItem {
            title: t.title,
            magnet: t.magnet,
            torrent: torrent_url,
            size: None,
            format_size: t.size,
            published_at: None,
        });
    }

    let mut result = Vec::with_capacity(group_order.len());
    for group_key in group_order {
        let items = items_by_group.remove(&group_key).unwrap_or_default();
        if group_key == "__ungrouped__" {
            result.push(RssSourceGroup {
                id: "__ungrouped__".to_string(),
                name: "全部/未归组".to_string(),
                rss: format!("{base_url}/rss/tags/{bangumi_tag_id}"),
                bgm_id: None,
                bgm_url: None,
                anime_key: Some(bangumi_tag_id.to_string()),
                update_day: None,
                items,
            });
            continue;
        }
        if let Some(team) = teams.get(&group_key) {
            let rss = if !team.tag_id.is_empty() {
                format!("{base_url}/rss/tags/{bangumi_tag_id}+{}", team.tag_id)
            } else {
                format!("{base_url}/rss/tags/{bangumi_tag_id}")
            };
            result.push(RssSourceGroup {
                id: team.id.clone(),
                name: if team.name.is_empty() {
                    group_key.clone()
                } else {
                    team.name.clone()
                },
                rss,
                bgm_id: None,
                bgm_url: None,
                anime_key: Some(bangumi_tag_id.to_string()),
                update_day: None,
                items,
            });
        } else {
            result.push(RssSourceGroup {
                id: group_key.clone(),
                name: group_key,
                rss: format!("{base_url}/rss/tags/{bangumi_tag_id}"),
                bgm_id: None,
                bgm_url: None,
                anime_key: Some(bangumi_tag_id.to_string()),
                update_day: None,
                items,
            });
        }
    }

    Ok(result)
}

fn fetch_tag_titles(
    base_url: &str,
    tag_ids: &[String],
    host: &dyn HostClient,
) -> Result<HashMap<String, String>, String> {
    if tag_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let body = json!({ "_ids": tag_ids }).to_string();
    let resp = http_post_json(host, &format!("{base_url}/api/tag/fetch"), &body)?;
    let tags: Vec<MoeTag> = serde_json::from_str(&resp).map_err(|e| e.to_string())?;
    let mut map = HashMap::with_capacity(tags.len());
    for t in tags {
        map.insert(t.id.clone(), pick_localized_title(&t));
    }
    Ok(map)
}

fn fetch_teams(
    base_url: &str,
    team_ids: &[String],
    host: &dyn HostClient,
) -> Result<HashMap<String, MoeTeam>, String> {
    if team_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let body = json!({ "_ids": team_ids }).to_string();
    let resp = http_post_json(host, &format!("{base_url}/api/team/fetch"), &body)?;
    let teams: Vec<MoeTeam> = serde_json::from_str(&resp).map_err(|e| e.to_string())?;
    let mut map = HashMap::with_capacity(teams.len());
    for t in teams {
        map.insert(t.id.clone(), t);
    }
    Ok(map)
}

fn pick_localized_title(tag: &MoeTag) -> String {
    for key in ["zh_cn", "zh_tw", "ja", "en"] {
        if let Some(v) = tag.locale.get(key).map(String::as_str).filter(|s| !s.trim().is_empty()) {
            return v.trim().to_string();
        }
    }
    tag.name.clone()
}

fn http_get(host: &dyn HostClient, url: &str) -> Result<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("Accept".to_string(), "application/json".to_string());
    let resp = host.http_fetch(&HostHttpRequest {
        method: "GET".to_string(),
        url: url.to_string(),
        headers,
        body: None,
        timeout_ms: Some(15000),
    })?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("HTTP {} from {}", resp.status, url));
    }
    Ok(resp.body)
}

fn http_post_json(host: &dyn HostClient, url: &str, body: &str) -> Result<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    headers.insert("Accept".to_string(), "application/json".to_string());
    let resp = host.http_fetch(&HostHttpRequest {
        method: "POST".to_string(),
        url: url.to_string(),
        headers,
        body: Some(body.to_string()),
        timeout_ms: Some(15000),
    })?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("HTTP {} from {}", resp.status, url));
    }
    Ok(resp.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ani_rss_x_sdk::HostHttpResponse;

    struct MockHost;

    impl HostClient for MockHost {
        fn log(&self, _level: &str, _message: &str) {}

        fn http_fetch(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
            let body = if req.url.ends_with("/api/bangumi/current") {
                r#"[{"_id":"b1","name":"Sousou no Frieren","showOn":5,"tag_id":"t_frieren","cover":"data/images/frieren.jpg"}]"#
            } else if req.url.ends_with("/api/tag/fetch") {
                r#"[{"_id":"t_frieren","name":"Sousou no Frieren","type":"bangumi","locale":{"zh_cn":"葬送的芙莉莲"}}]"#
            } else if req.url.ends_with("/api/tag/search") {
                r#"{"success":true,"found":true,"tag":[{"_id":"t_frieren","name":"Sousou no Frieren","type":"bangumi","locale":{"zh_cn":"葬送的芙莉莲"}}]}"#
            } else if req.url.ends_with("/api/torrent/search") {
                r#"{"torrents":[{"_id":"tor1","title":"[LoliHouse] Frieren - 01","team_id":"team_lh","magnet":"magnet:?xt=urn:btih:abc","size":"512 MB"}]}"#
            } else if req.url.ends_with("/api/team/fetch") {
                r#"[{"_id":"team_lh","name":"LoliHouse","tag_id":"tag_lh"}]"#
            } else {
                return Err(format!("unexpected url: {}", req.url));
            };
            Ok(HostHttpResponse {
                status: 200,
                headers: BTreeMap::new(),
                body: body.to_string(),
            })
        }

        fn kv_get(&self, _key: &str) -> Option<String> {
            None
        }

        fn kv_set(&self, _key: &str, _value: Option<&str>) {}
    }

    #[test]
    fn lists_current_season_with_localized_titles() {
        let req = EnvelopeRequest {
            abi: 1,
            request_id: "r1".to_string(),
            method: "rss_source.list_catalog".to_string(),
            config: BTreeMap::new(),
            payload: BTreeMap::new(),
        };
        let resp = handle(req, &MockHost);
        assert!(resp.ok, "err={:?}", resp.error);
        let catalog: RssSourceCatalog = serde_json::from_value(resp.data.unwrap()).unwrap();
        assert_eq!(catalog.total_item, 1);
        assert_eq!(catalog.weeks[5].week_label, "星期五");
        assert_eq!(catalog.weeks[5].items[0].title, "葬送的芙莉莲");
        assert_eq!(catalog.weeks[5].items[0].id, "t_frieren");
        assert_eq!(
            catalog.weeks[5].items[0].cover.as_deref(),
            Some("https://bangumi.moe/data/images/frieren.jpg")
        );
    }

    #[test]
    fn lists_groups_and_builds_combined_rss_url() {
        let mut payload = BTreeMap::new();
        payload.insert("id".to_string(), json!("t_frieren"));
        let req = EnvelopeRequest {
            abi: 1,
            request_id: "r2".to_string(),
            method: "rss_source.list_groups".to_string(),
            config: BTreeMap::new(),
            payload,
        };
        let resp = handle(req, &MockHost);
        assert!(resp.ok, "err={:?}", resp.error);
        let groups: Vec<RssSourceGroup> = serde_json::from_value(resp.data.unwrap()).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "LoliHouse");
        assert_eq!(
            groups[0].rss,
            "https://bangumi.moe/rss/tags/t_frieren+tag_lh"
        );
        assert_eq!(groups[0].items.len(), 1);
        assert_eq!(groups[0].items[0].format_size.as_deref(), Some("512 MB"));
    }
}
