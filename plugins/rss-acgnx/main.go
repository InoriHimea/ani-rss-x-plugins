package main

import (
	"fmt"
	"net/url"
	"sort"
	"strconv"
	"strings"

	"github.com/InoriHimea/ani-rss-x-plugins/sdk/go/anirssx"
)

func init() {
	anirssx.Register(handle)
}

type rssItem struct {
	Title       string
	Description string
	Author      string
	PubDate     string
	Enclosure   string
}

func handle(req anirssx.EnvelopeRequest, host anirssx.HostClient) anirssx.EnvelopeResponse {
	baseURL := strings.TrimRight(cfgStr(req.Config, "baseUrl", "https://share.acgnx.se"), "/")
	defaultSort := cfgStr(req.Config, "defaultSortId", "1")
	host.Log("INFO", "rss-acgnx invoked: "+req.Method)

	switch req.Method {
	case "rss_source.list_catalog":
		return handleListCatalog(req, baseURL, defaultSort, host)
	case "rss_source.list_groups":
		return handleListGroups(req, baseURL, defaultSort, host)
	default:
		return anirssx.Err("unsupported method: " + req.Method)
	}
}

func cfgStr(cfg map[string]any, key, fallback string) string {
	if cfg == nil {
		return fallback
	}
	if v, ok := cfg[key]; ok {
		if s, ok := v.(string); ok && strings.TrimSpace(s) != "" {
			return strings.TrimSpace(s)
		}
	}
	return fallback
}

func unescapeBasic(s string) string {
	s = strings.TrimSpace(s)
	if strings.HasPrefix(s, "<![CDATA[") && strings.HasSuffix(s, "]]>") {
		s = s[9 : len(s)-3]
	}
	s = strings.ReplaceAll(s, "&amp;", "&")
	s = strings.ReplaceAll(s, "&lt;", "<")
	s = strings.ReplaceAll(s, "&gt;", ">")
	s = strings.ReplaceAll(s, "&quot;", `"`)
	s = strings.ReplaceAll(s, "&#39;", "'")
	return strings.TrimSpace(s)
}

func extractTag(block, tag string) string {
	open := "<" + tag
	i := strings.Index(block, open)
	if i < 0 {
		return ""
	}
	gt := strings.IndexByte(block[i+len(open):], '>')
	if gt < 0 {
		return ""
	}
	start := i + len(open) + gt + 1
	end := strings.Index(block[start:], "</"+tag+">")
	if end < 0 {
		return ""
	}
	return unescapeBasic(block[start : start+end])
}

func extractEnclosureURL(block string) string {
	i := strings.Index(block, "<enclosure")
	if i < 0 {
		return ""
	}
	end := strings.IndexByte(block[i:], '>')
	if end < 0 {
		return ""
	}
	tag := block[i : i+end]
	u := strings.Index(tag, `url="`)
	if u < 0 {
		return ""
	}
	rest := tag[u+5:]
	q := strings.IndexByte(rest, '"')
	if q < 0 {
		return ""
	}
	return unescapeBasic(rest[:q])
}

func parseRSSItems(body string, maxItems int) []rssItem {
	var out []rssItem
	rest := body
	for len(out) < maxItems {
		s := strings.Index(rest, "<item>")
		if s < 0 {
			break
		}
		rest = rest[s+6:]
		e := strings.Index(rest, "</item>")
		if e < 0 {
			break
		}
		blk := rest[:e]
		rest = rest[e+7:]
		out = append(out, rssItem{
			Title:       extractTag(blk, "title"),
			Description: extractTag(blk, "description"),
			Author:      extractTag(blk, "author"),
			PubDate:     extractTag(blk, "pubDate"),
			Enclosure:   extractEnclosureURL(blk),
		})
	}
	return out
}

func fetchItems(feedURL string, maxItems int, host anirssx.HostClient) ([]rssItem, error) {
	resp, err := host.HttpFetch(anirssx.HostHttpRequest{
		Method: "GET",
		URL:    feedURL,
		Headers: map[string]string{
			"Accept":     "application/rss+xml, application/xml, text/xml, */*",
			"User-Agent": "ANI-RSS-X/rss-acgnx-wasm",
		},
		TimeoutMs: 15000,
	})
	if err != nil {
		return nil, err
	}
	if resp.Status < 200 || resp.Status >= 300 {
		return nil, fmt.Errorf("AcgnX HTTP %d for %s", resp.Status, feedURL)
	}
	return parseRSSItems(resp.Body, maxItems), nil
}

func popLeadingBracket(s string) (string, string, bool) {
	s = strings.TrimSpace(s)
	var closeTok string
	var openLen int
	switch {
	case strings.HasPrefix(s, "["):
		closeTok = "]"
		openLen = 1
	case strings.HasPrefix(s, "【"):
		closeTok = "】"
		openLen = len("【")
	default:
		return "", s, false
	}
	end := strings.Index(s[openLen:], closeTok)
	if end <= 0 || end > 120 {
		return "", s, false
	}
	inner := strings.TrimSpace(s[openLen : openLen+end])
	rest := strings.TrimSpace(s[openLen+end+len(closeTok):])
	return inner, rest, true
}

func stripTrailingBrackets(s string) string {
	for i := 0; i < 6; i++ {
		s = strings.TrimSpace(s)
		if strings.HasSuffix(s, "]") {
			if idx := strings.LastIndexByte(s, '['); idx > 0 {
				s = strings.TrimSpace(s[:idx])
				continue
			}
		}
		if strings.HasSuffix(s, "】") {
			if idx := strings.LastIndex(s, "【"); idx > 0 {
				s = strings.TrimSpace(s[:idx])
				continue
			}
		}
		break
	}
	return s
}

func stripEpisodeSuffix(s string) string {
	if idx := strings.Index(s, " - "); idx > 1 {
		after := strings.TrimSpace(s[idx+3:])
		if len(after) > 0 && after[0] >= '0' && after[0] <= '9' {
			s = strings.TrimSpace(s[:idx])
		}
	}
	upper := strings.ToUpper(s)
	for i := 1; i+3 < len(upper); i++ {
		if upper[i-1] == ' ' && upper[i] == 'S' && upper[i+1] >= '0' && upper[i+1] <= '9' {
			if e := strings.IndexByte(upper[i+1:], 'E'); e >= 1 && e <= 2 {
				s = strings.TrimSpace(s[:i])
				break
			}
		}
	}
	return s
}

func extractGroupAndCleanTitle(rawTitle, author string) (string, string) {
	t := strings.TrimSpace(rawTitle)
	group := ""
	if inner, rest, ok := popLeadingBracket(t); ok && rest != "" {
		group = inner
		t = rest
	}
	if group == "" {
		group = strings.TrimSpace(author)
	}
	if group == "" {
		group = "默认字幕组"
	}

	if strings.HasPrefix(t, "★") {
		if end := strings.Index(t[len("★"):], "★"); end >= 0 && end < 60 {
			t = strings.TrimSpace(t[len("★")+end+len("★"):])
		}
	}
	if inner, _, ok := popLeadingBracket(t); ok && inner != "" {
		t = inner
	}
	t = stripTrailingBrackets(t)
	t = stripEpisodeSuffix(t)
	for _, sep := range []string{" / ", "／", " | "} {
		if idx := strings.Index(t, sep); idx > 1 {
			t = strings.TrimSpace(t[:idx])
		}
	}
	t = strings.Join(strings.Fields(t), " ")
	if t == "" {
		t = strings.TrimSpace(rawTitle)
	}
	return group, t
}

func extractFormatSize(desc string) (string, *int64) {
	parts := strings.Split(desc, "|")
	for _, p := range parts {
		txt := strings.TrimSpace(p)
		if len(txt) < 3 || len(txt) > 16 {
			continue
		}
		upper := strings.ToUpper(strings.ReplaceAll(txt, " ", ""))
		mult := float64(0)
		numStr := ""
		switch {
		case strings.HasSuffix(upper, "TIB"):
			mult, numStr = 1024*1024*1024*1024, strings.TrimSuffix(upper, "TIB")
		case strings.HasSuffix(upper, "TB"):
			mult, numStr = 1000*1000*1000*1000, strings.TrimSuffix(upper, "TB")
		case strings.HasSuffix(upper, "GIB"):
			mult, numStr = 1024*1024*1024, strings.TrimSuffix(upper, "GIB")
		case strings.HasSuffix(upper, "GB"):
			mult, numStr = 1000*1000*1000, strings.TrimSuffix(upper, "GB")
		case strings.HasSuffix(upper, "MIB"):
			mult, numStr = 1024*1024, strings.TrimSuffix(upper, "MIB")
		case strings.HasSuffix(upper, "MB"):
			mult, numStr = 1000*1000, strings.TrimSuffix(upper, "MB")
		case strings.HasSuffix(upper, "KIB"):
			mult, numStr = 1024, strings.TrimSuffix(upper, "KIB")
		case strings.HasSuffix(upper, "KB"):
			mult, numStr = 1000, strings.TrimSuffix(upper, "KB")
		}
		if mult > 0 {
			if v, err := strconv.ParseFloat(numStr, 64); err == nil && v > 0 {
				b := int64(v * mult)
				return txt, &b
			}
		}
	}
	return "", nil
}

func weekdayLabel(pubDate string) string {
	s := strings.TrimSpace(pubDate)
	if len(s) >= 3 {
		switch strings.ToLower(s[:3]) {
		case "sun":
			return "星期日"
		case "mon":
			return "星期一"
		case "tue":
			return "星期二"
		case "wed":
			return "星期三"
		case "thu":
			return "星期四"
		case "fri":
			return "星期五"
		case "sat":
			return "星期六"
		}
	}
	return "最新更新"
}

func buildSeasons(activeSort string) []anirssx.RssSourceSeason {
	defs := []struct{ val, label string }{
		{"1", "动画"},
		{"2", "季度全集"},
		{"0", "全部资源"},
	}
	out := make([]anirssx.RssSourceSeason, 0, len(defs))
	for _, d := range defs {
		sel := d.val == activeSort
		out = append(out, anirssx.RssSourceSeason{
			Value:    d.val,
			Label:    d.label,
			Selected: &sel,
		})
	}
	return out
}

func buildFeedURL(baseURL, sortID, keyword string) string {
	q := url.Values{}
	if sortID != "" && sortID != "0" {
		q.Set("sort_id", sortID)
	}
	if strings.TrimSpace(keyword) != "" {
		q.Set("keyword", strings.TrimSpace(keyword))
	}
	enc := q.Encode()
	if enc == "" {
		return baseURL + "/rss.xml"
	}
	return baseURL + "/rss.xml?" + enc
}

func handleListCatalog(req anirssx.EnvelopeRequest, baseURL, defaultSort string, host anirssx.HostClient) anirssx.EnvelopeResponse {
	sortID := strings.TrimSpace(anirssx.DecodePayloadString(req.Payload, "season"))
	if sortID == "" {
		sortID = defaultSort
	}
	text := strings.TrimSpace(anirssx.DecodePayloadString(req.Payload, "text"))
	feedURL := buildFeedURL(baseURL, sortID, text)

	items, err := fetchItems(feedURL, 100, host)
	if err != nil {
		return anirssx.Err(err.Error())
	}

	seen := map[string]bool{}
	weekBuckets := map[string][]anirssx.RssSourceAnimeItem{}
	weekOrder := []string{"星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "最新更新"}
	total := 0

	for _, it := range items {
		_, cleanTitle := extractGroupAndCleanTitle(it.Title, it.Author)
		key := strings.ToLower(cleanTitle)
		if key == "" || seen[key] {
			continue
		}
		seen[key] = true
		wk := weekdayLabel(it.PubDate)
		idVal := sortID + "|" + cleanTitle
		weekBuckets[wk] = append(weekBuckets[wk], anirssx.RssSourceAnimeItem{
			ID:    idVal,
			Title: cleanTitle,
			URL:   buildFeedURL(baseURL, sortID, cleanTitle),
		})
		total++
	}

	var weeks []anirssx.RssSourceWeek
	for _, w := range weekOrder {
		if list := weekBuckets[w]; len(list) > 0 {
			weeks = append(weeks, anirssx.RssSourceWeek{
				WeekLabel: w,
				Items:     list,
			})
		}
	}

	return anirssx.OK(anirssx.RssSourceCatalog{
		Seasons:   buildSeasons(sortID),
		Weeks:     weeks,
		TotalItem: total,
	})
}

func handleListGroups(req anirssx.EnvelopeRequest, baseURL, defaultSort string, host anirssx.HostClient) anirssx.EnvelopeResponse {
	rawID := strings.TrimSpace(anirssx.DecodePayloadString(req.Payload, "id"))
	title := strings.TrimSpace(anirssx.DecodePayloadString(req.Payload, "title"))
	sortID := defaultSort
	queryTitle := title

	if rawID != "" {
		if parts := strings.SplitN(rawID, "|", 2); len(parts) == 2 {
			if parts[0] != "" {
				sortID = parts[0]
			}
			if queryTitle == "" {
				queryTitle = strings.TrimSpace(parts[1])
			}
		} else if queryTitle == "" {
			queryTitle = rawID
		}
	}
	if queryTitle == "" {
		return anirssx.Err("missing payload.id or payload.title")
	}

	feedURL := buildFeedURL(baseURL, sortID, queryTitle)
	items, err := fetchItems(feedURL, 80, host)
	if err != nil {
		return anirssx.Err(err.Error())
	}

	groupMap := map[string]*anirssx.RssSourceGroup{}
	for _, it := range items {
		groupName, _ := extractGroupAndCleanTitle(it.Title, it.Author)
		g, ok := groupMap[groupName]
		if !ok {
			rssKeyword := queryTitle
			if groupName != "默认字幕组" && !strings.Contains(groupName, "鏡像") {
				rssKeyword = queryTitle + " " + groupName
			}
			g = &anirssx.RssSourceGroup{
				ID:        groupName,
				Name:      groupName,
				RSS:       buildFeedURL(baseURL, sortID, rssKeyword),
				AnimeKey:  queryTitle,
				UpdateDay: weekdayLabel(it.PubDate),
			}
			groupMap[groupName] = g
		}
		fmtSize, bytes := extractFormatSize(it.Description)
		magnet := ""
		torrent := ""
		if strings.HasPrefix(it.Enclosure, "magnet:") {
			magnet = it.Enclosure
		} else {
			torrent = it.Enclosure
		}
		g.Items = append(g.Items, anirssx.RssSourceItem{
			Title:      strings.TrimSpace(it.Title),
			Magnet:     magnet,
			Torrent:    torrent,
			Size:       bytes,
			FormatSize: fmtSize,
		})
	}

	groups := make([]anirssx.RssSourceGroup, 0, len(groupMap))
	for _, g := range groupMap {
		groups = append(groups, *g)
	}
	sort.Slice(groups, func(i, j int) bool {
		if len(groups[i].Items) != len(groups[j].Items) {
			return len(groups[i].Items) > len(groups[j].Items)
		}
		return groups[i].Name < groups[j].Name
	})
	return anirssx.OK(groups)
}

func main() {}
