package main

import (
	"encoding/xml"
	"fmt"
	"net/url"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"time"

	"github.com/InoriHimea/ani-rss-x-plugins/sdk/go/anirssx"
)

func init() {
	anirssx.Register(handle)
}

type rssFeed struct {
	Channel struct {
		Title string    `xml:"title"`
		Items []rssItem `xml:"item"`
	} `xml:"channel"`
}

type rssItem struct {
	Title       string `xml:"title"`
	Link        string `xml:"link"`
	Description string `xml:"description"`
	Author      string `xml:"author"`
	PubDate     string `xml:"pubDate"`
	Category    string `xml:"category"`
	Enclosure   struct {
		URL    string `xml:"url,attr"`
		Length int64  `xml:"length,attr"`
	} `xml:"enclosure"`
}

var (
	reLeadingBracket = regexp.MustCompile(`^\s*[\[【]([^\]】]{1,40})[\]】]\s*`)
	reSizeInDesc     = regexp.MustCompile(`(?i)\|\s*([0-9]+(?:\.[0-9]+)?\s*(?:TB|GB|MB|KB|TiB|GiB|MiB|KiB))\s*\|`)
	reSeasonBanner   = regexp.MustCompile(`^★[^★]{1,20}★\s*`)
	reTrailingTags   = regexp.MustCompile(`\s*[\[【][^\]】]*[\]】]\s*$`)
	reEpisodeSuffix  = regexp.MustCompile(`(?i)\s*(?:-\s*\d{1,3}(?:v\d)?|S\d{1,2}E\d{1,3}|第?\d{1,3}[话話集]|EP?\d{1,3}).*$`)
	reSpace          = regexp.MustCompile(`\s+`)
)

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

func fetchFeed(feedURL string, host anirssx.HostClient) (*rssFeed, error) {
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
	var feed rssFeed
	if err := xml.Unmarshal([]byte(resp.Body), &feed); err != nil {
		return nil, fmt.Errorf("parse AcgnX RSS XML: %w", err)
	}
	return &feed, nil
}

func extractGroupAndCleanTitle(rawTitle, author string) (string, string) {
	t := strings.TrimSpace(rawTitle)
	group := ""
	if m := reLeadingBracket.FindStringSubmatch(t); len(m) == 2 {
		group = strings.TrimSpace(m[1])
		t = strings.TrimSpace(t[len(m[0]):])
	}
	if group == "" {
		group = strings.TrimSpace(author)
	}
	if group == "" {
		group = "默认字幕组"
	}

	t = reSeasonBanner.ReplaceAllString(t, "")
	// If the title itself starts with a bracket like [葬送的芙莉莲 / Frieren][01], unwrap the first bracket.
	if strings.HasPrefix(t, "[") || strings.HasPrefix(t, "【") {
		if m := reLeadingBracket.FindStringSubmatch(t); len(m) == 2 {
			t = strings.TrimSpace(m[1])
		}
	}
	// Strip trailing bracketed metadata and episode suffixes.
	for i := 0; i < 6; i++ {
		next := reTrailingTags.ReplaceAllString(t, "")
		if next == t {
			break
		}
		t = strings.TrimSpace(next)
	}
	t = strings.TrimSpace(reEpisodeSuffix.ReplaceAllString(t, ""))
	// Keep primary title before " / " or "／"
	for _, sep := range []string{" / ", "／", " | "} {
		if idx := strings.Index(t, sep); idx > 1 {
			t = strings.TrimSpace(t[:idx])
		}
	}
	t = strings.TrimSpace(reSpace.ReplaceAllString(t, " "))
	if t == "" {
		t = strings.TrimSpace(rawTitle)
	}
	return group, t
}

func extractFormatSize(desc string) (string, *int64) {
	m := reSizeInDesc.FindStringSubmatch(desc)
	if len(m) < 2 {
		return "", nil
	}
	txt := strings.TrimSpace(m[1])
	upper := strings.ToUpper(strings.ReplaceAll(txt, " ", ""))
	mult := float64(1)
	numStr := upper
	switch {
	case strings.HasSuffix(upper, "TIB"):
		mult = 1024 * 1024 * 1024 * 1024
		numStr = strings.TrimSuffix(upper, "TIB")
	case strings.HasSuffix(upper, "TB"):
		mult = 1000 * 1000 * 1000 * 1000
		numStr = strings.TrimSuffix(upper, "TB")
	case strings.HasSuffix(upper, "GIB"):
		mult = 1024 * 1024 * 1024
		numStr = strings.TrimSuffix(upper, "GIB")
	case strings.HasSuffix(upper, "GB"):
		mult = 1000 * 1000 * 1000
		numStr = strings.TrimSuffix(upper, "GB")
	case strings.HasSuffix(upper, "MIB"):
		mult = 1024 * 1024
		numStr = strings.TrimSuffix(upper, "MIB")
	case strings.HasSuffix(upper, "MB"):
		mult = 1000 * 1000
		numStr = strings.TrimSuffix(upper, "MB")
	case strings.HasSuffix(upper, "KIB"):
		mult = 1024
		numStr = strings.TrimSuffix(upper, "KIB")
	case strings.HasSuffix(upper, "KB"):
		mult = 1000
		numStr = strings.TrimSuffix(upper, "KB")
	}
	if v, err := strconv.ParseFloat(numStr, 64); err == nil && v > 0 {
		b := int64(v * mult)
		return txt, &b
	}
	return txt, nil
}

func weekdayLabel(pubDate string) string {
	layouts := []string{
		time.RFC1123Z,
		time.RFC1123,
		"Mon, 2 Jan 2006 15:04:05 -0700",
		"Mon, 2 Jan 2006 15:04:05 MST",
	}
	for _, layout := range layouts {
		if tm, err := time.Parse(layout, strings.TrimSpace(pubDate)); err == nil {
			names := []string{"星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"}
			return names[int(tm.Weekday())]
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

	feed, err := fetchFeed(feedURL, host)
	if err != nil {
		return anirssx.Err(err.Error())
	}

	seen := map[string]bool{}
	weekBuckets := map[string][]anirssx.RssSourceAnimeItem{}
	weekOrder := []string{"星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "最新更新"}
	total := 0

	for _, it := range feed.Channel.Items {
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
		if items := weekBuckets[w]; len(items) > 0 {
			weeks = append(weeks, anirssx.RssSourceWeek{
				WeekLabel: w,
				Items:     items,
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
	feed, err := fetchFeed(feedURL, host)
	if err != nil {
		return anirssx.Err(err.Error())
	}

	groupMap := map[string]*anirssx.RssSourceGroup{}
	for _, it := range feed.Channel.Items {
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
		if strings.HasPrefix(it.Enclosure.URL, "magnet:") {
			magnet = it.Enclosure.URL
		} else {
			torrent = it.Enclosure.URL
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
