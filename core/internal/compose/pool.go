package compose

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"

	"github.com/dlclark/regexp2"
	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/controlpb"
)

type Source struct {
	ID   string
	Name string
	YAML []byte
}

type node struct {
	name     string
	original string
	source   int
	kind     string
	region   string
	mapping  map[string]any
	id       string
	via      string
}

type subscription struct {
	proxies []map[string]any
	profile map[string]any
	read    *Normalized
}

func parseSubscription(data []byte) (*subscription, error) {
	return parseWithTemplate(data, nil)
}

func parseWithTemplate(data []byte, template *rules.Client) (*subscription, error) {
	if len(bytes.TrimSpace(data)) == 0 {
		return nil, errors.New("the subscription is empty")
	}
	read, err := Normalize(data, template)
	if err != nil {
		return nil, err
	}
	proxies, err := proxyMappings(read.Profile["proxies"])
	if err != nil {
		return nil, err
	}
	return &subscription{proxies: proxies, profile: read.Profile, read: read}, nil
}

func proxyMappings(raw any) ([]map[string]any, error) {
	if raw == nil {
		return nil, nil
	}
	items, ok := raw.([]any)
	if !ok {
		return nil, errors.New("proxies must be a list")
	}
	out := make([]map[string]any, 0, len(items))
	for _, item := range items {
		if mapping, ok := item.(map[string]any); ok {
			out = append(out, mapping)
		}
	}
	return out, nil
}

func (s *subscription) named(yield func(name string, mapping map[string]any) bool) {
	seen := map[string]bool{}
	for _, mapping := range s.proxies {
		name, _ := mapping["name"].(string)
		if name == "" || seen[name] {
			continue
		}
		seen[name] = true
		if !yield(name, mapping) {
			return
		}
	}
}

func (s *subscription) count(key string) int {
	items, _ := s.profile[key].([]any)
	return len(items)
}

var adapterTypes = map[string]string{
	"ss": "Shadowsocks", "ssr": "ShadowsocksR", "socks5": "Socks5", "http": "Http",
	"vmess": "Vmess", "vless": "Vless", "snell": "Snell", "trojan": "Trojan",
	"hysteria": "Hysteria", "hysteria2": "Hysteria2", "wireguard": "WireGuard", "tuic": "Tuic",
	"shadowquic": "ShadowQuic", "gost-relay": "GostRelay", "direct": "Direct", "dns": "Dns",
	"reject": "Reject", "rematch": "Rematch", "ssh": "Ssh", "mieru": "Mieru", "anytls": "AnyTLS",
	"sudoku": "Sudoku", "masque": "Masque", "trusttunnel": "TrustTunnel", "openvpn": "OpenVPN",
	"tailscale": "Tailscale", "zerotier": "ZeroTier", "easytier": "EasyTier",
	"naive": "Naive", "nowhere": "Nowhere",
}

var meshTypes = map[string]bool{"tailscale": true, "zerotier": true, "easytier": true}

func isMesh(mapping map[string]any) bool {
	kind, _ := mapping["type"].(string)
	return meshTypes[kind]
}

func adapterType(mapping map[string]any) string {
	kind, _ := mapping["type"].(string)
	if adapter, ok := adapterTypes[kind]; ok {
		return adapter
	}
	return kind
}

type nameMatcher struct {
	re       *regexp2.Regexp
	timedOut bool
}

func newInfoFilter(pattern string) (*nameMatcher, error) {
	if pattern == "" {
		return nil, nil
	}
	re, err := compilePattern(pattern)
	if err != nil {
		return nil, fmt.Errorf("info filter %q: %w", pattern, err)
	}
	return &nameMatcher{re: re}, nil
}

func (f *nameMatcher) matches(name string) bool {
	if f == nil || f.timedOut {
		return false
	}
	found, err := f.re.MatchString(name)
	f.timedOut = err != nil
	return err == nil && found
}

func Inspect(data []byte, infoPattern string, template *rules.Client) (*controlpb.InspectSourceResponse, error) {
	filter, err := newInfoFilter(infoPattern)
	if err != nil {
		return nil, err
	}
	parsed, err := parseWithTemplate(data, template)
	if err != nil {
		return nil, err
	}
	out := &controlpb.InspectSourceResponse{
		GroupCount: uint32(parsed.count("proxy-groups")),
		RuleCount:  uint32(parsed.count("rules")),
	}
	out.HasRules = parsed.read.Template == nil && parsed.read.HasRules()
	if out.HasRules {
		routing, err := json.Marshal(map[string]any{
			"proxy-groups":   parsed.profile["proxy-groups"],
			"rules":          parsed.profile["rules"],
			"rule-providers": parsed.profile["rule-providers"],
		})
		if err != nil {
			return nil, err
		}
		document := string(routing)
		out.RoutingJson = &document
	}
	for _, warning := range parsed.read.Warnings {
		out.Warnings = append(out.Warnings, &controlpb.SourceWarning{Code: warning.Code, Detail: warning.Detail})
	}
	for name, mapping := range parsed.named {
		mesh := isMesh(mapping)
		out.Nodes = append(out.Nodes, &controlpb.SourceNode{
			Name:   name,
			Type:   adapterType(mapping),
			Region: RegionOf(name),
			Info:   !mesh && filter.matches(name),
			Mesh:   mesh,
		})
	}
	if filter != nil && filter.timedOut {
		out.Warnings = append(out.Warnings, &controlpb.SourceWarning{Code: "regex_timeout", Detail: "info filter timed out"})
	}
	return out, nil
}

func buildPool(sources []Source, filter *nameMatcher, taken map[string]bool) (pool, mesh []*node, err error) {
	var regions map[string]string
	if len(sources) > 1 {
		regions = make(map[string]string)
	}
	for index, source := range sources {
		parsed, err := parseSubscription(source.YAML)
		if err != nil {
			return nil, nil, fmt.Errorf("subscription %q: %w", source.Name, err)
		}
		for original, mapping := range parsed.named {
			meshOutbound := isMesh(mapping)
			if !meshOutbound && filter.matches(original) {
				continue
			}
			name := original
			if taken[name] {
				name = original + " · " + source.Name
				for n := 2; taken[name]; n++ {
					name = original + " · " + source.Name + " " + strconv.Itoa(n)
				}
			}
			taken[name] = true
			renamed := make(map[string]any, len(mapping))
			for key, value := range mapping {
				renamed[key] = value
			}
			renamed["name"] = name
			region, ok := regions[original]
			if !ok {
				region = RegionOf(original)
				if regions != nil {
					regions[original] = region
				}
			}
			n := &node{
				name:     name,
				original: original,
				source:   index,
				kind:     adapterType(mapping),
				region:   region,
				mapping:  renamed,
			}
			if meshOutbound {
				n.id = meshPrefix + source.ID + "/" + original
				mesh = append(mesh, n)
			} else {
				pool = append(pool, n)
			}
		}
	}
	return pool, mesh, nil
}
