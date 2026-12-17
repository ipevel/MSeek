package compose

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"

	"github.com/dlclark/regexp2"
)

const PlanVersion = 1

const (
	localeZH = "zh"
	localeEN = "en"

	kindBuiltin = "builtin"
	kindRegion  = "region"
	kindCustom  = "custom"

	GroupProxy   = "proxy"
	GroupAuto    = "auto"
	regionPrefix = "region:"
	allRegions   = "region:*"

	FallbackEntry = "fallback"

	EgressWarp    = "egress:warp"
	EgressVpnGate = "egress:vpngate"
	meshPrefix    = "mesh:"
)

var groupTypes = []string{"select", "url-test", "fallback", "load-balance"}

var loadBalanceStrategies = []string{"consistent-hashing", "round-robin", "sticky-sessions"}

var outbounds = []string{"DIRECT", "REJECT", "REJECT-DROP"}

var reservedNames = []string{"DIRECT", "REJECT", "REJECT-DROP", "PASS", "COMPATIBLE", "GLOBAL"}

type Plan struct {
	Providers map[string]any `json:"rule_providers,omitempty"`
	Version   int            `json:"version"`
	Locale    string         `json:"locale"`
	TestURL   string         `json:"test_url,omitempty"`
	Groups    []PlanGroup    `json:"groups,omitempty"`
	Rules     []RuleEntry    `json:"rules,omitempty"`
	Fallback  string         `json:"fallback"`
	Egress    Egress         `json:"egress,omitzero"`
}

type Egress struct {
	Warp    ExitSettings    `json:"warp,omitzero"`
	VpnGate VpnGateSettings `json:"vpngate,omitzero"`
}

type ExitSettings struct {
	Via string `json:"via,omitempty"`
}

type VpnGateSettings struct {
	Via       string   `json:"via,omitempty"`
	Countries []string `json:"countries,omitempty"`
	Count     int      `json:"count,omitempty"`
	Mode      string   `json:"mode,omitempty"`
}

const (
	VpnGatePerSite    = "per-site"
	VpnGateSingle     = "single"
	MaxVpnGateServers = 10
)

type PlanGroup struct {
	ID      string       `json:"id"`
	Kind    string       `json:"kind"`
	Name    string       `json:"name,omitempty"`
	Type    string       `json:"type,omitempty"`
	Hidden  bool         `json:"hidden,omitempty"`
	Members *Members     `json:"members,omitempty"`
	Options GroupOptions `json:"options,omitzero"`
}

type Members struct {
	All       bool           `json:"all,omitempty"`
	Regions   []string       `json:"regions,omitempty"`
	Sources   []string       `json:"sources,omitempty"`
	Name      *NameMatch     `json:"name,omitempty"`
	Exclude   *NameMatch     `json:"exclude,omitempty"`
	Nodes     []NodeRef      `json:"nodes,omitempty"`
	Others    []string       `json:"others,omitempty"`
	NodeOrder []NodePosition `json:"node_order,omitempty"`
}

type NodePosition struct {
	Name  string `json:"name"`
	After int    `json:"after"`
}

type NameMatch struct {
	Mode    string `json:"mode"`
	Pattern string `json:"pattern"`

	matcher *nameMatcher
}

type NodeRef struct {
	Source string `json:"source"`
	Name   string `json:"name"`
}

type GroupOptions struct {
	URL       string `json:"url,omitempty"`
	Interval  int    `json:"interval,omitempty"`
	Tolerance int    `json:"tolerance,omitempty"`
	Timeout   int    `json:"timeout,omitempty"`
	Lazy      *bool  `json:"lazy,omitempty"`
	Strategy  string `json:"strategy,omitempty"`
}

type RuleEntry struct {
	ID      string     `json:"id"`
	Kind    string     `json:"kind,omitempty"`
	Enabled *bool      `json:"enabled,omitempty"`
	Items   []RuleItem `json:"items"`
	Target  string     `json:"target"`
}

func (e *RuleEntry) enabled() bool { return e.Enabled == nil || *e.Enabled }

type RuleItem struct {
	Type      string `json:"type"`
	Value     string `json:"value"`
	NoResolve bool   `json:"no_resolve,omitempty"`
}

var itemTypes = []string{
	"DOMAIN", "DOMAIN-SUFFIX", "DOMAIN-KEYWORD", "DOMAIN-REGEX", "DOMAIN-WILDCARD", "GEOSITE",
	"GEOIP", "IP-CIDR", "IP-CIDR6", "IP-SUFFIX", "IP-ASN",
	"SRC-GEOIP", "SRC-IP-ASN", "SRC-IP-CIDR", "SRC-IP-SUFFIX", "SRC-PORT", "DST-PORT",
	"IN-PORT", "IN-TYPE", "IN-USER", "IN-NAME",
	"PROCESS-NAME", "PROCESS-PATH", "PROCESS-NAME-REGEX", "PROCESS-PATH-REGEX",
	"PROCESS-NAME-WILDCARD", "PROCESS-PATH-WILDCARD", "NETWORK", "UID", "DSCP",
	"AND", "OR", "NOT",
}

var commaTypes = []string{"AND", "OR", "NOT", "DOMAIN-REGEX", "PROCESS-NAME-REGEX", "PROCESS-PATH-REGEX"}

var resolvingTypes = []string{"GEOIP", "IP-CIDR", "IP-CIDR6", "IP-SUFFIX", "IP-ASN"}

func ParsePlan(data []byte) (*Plan, error) {
	if len(bytes.TrimSpace(data)) == 0 {
		return nil, errors.New("the plan is empty")
	}
	var plan Plan
	if err := json.Unmarshal(data, &plan); err != nil {
		return nil, err
	}
	if plan.Version != PlanVersion {
		return nil, fmt.Errorf("plan version %d is not supported; this core reads version %d", plan.Version, PlanVersion)
	}
	switch plan.Locale {
	case "":
		plan.Locale = localeZH
	case localeZH, localeEN:
	default:
		return nil, fmt.Errorf("unknown locale %q", plan.Locale)
	}
	if err := plan.checkGroups(); err != nil {
		return nil, err
	}
	if err := plan.checkRules(); err != nil {
		return nil, err
	}
	if err := plan.checkEgress(); err != nil {
		return nil, err
	}
	return &plan, nil
}

func (p *Plan) group(id string) *PlanGroup {
	for i := range p.Groups {
		if p.Groups[i].ID == id {
			return &p.Groups[i]
		}
	}
	return nil
}

func (p *Plan) checkGroups() error {
	seen := map[string]bool{}
	for i := range p.Groups {
		group := &p.Groups[i]
		if seen[group.ID] {
			return fmt.Errorf("group %q appears twice", group.ID)
		}
		seen[group.ID] = true
		label := fmt.Sprintf("group %q", group.ID)
		switch group.Kind {
		case kindBuiltin:
			if group.ID != GroupProxy && group.ID != GroupAuto {
				return fmt.Errorf("%s: the built-in groups are %q and %q", label, GroupProxy, GroupAuto)
			}
		case kindRegion:
			code, ok := strings.CutPrefix(group.ID, regionPrefix)
			if !ok {
				return fmt.Errorf("%s: a region group's id is %q and the region code", label, regionPrefix)
			}
			if _, err := regionByCode(code); err != nil {
				return fmt.Errorf("%s: %w", label, err)
			}
			group.Members = nil
		case kindCustom:
			if group.ID == "" || group.ID == GroupProxy || group.ID == GroupAuto ||
				strings.HasPrefix(group.ID, regionPrefix) || slices.Contains(reservedNames, group.ID) {
				return fmt.Errorf("%s: a custom group needs an id of its own", label)
			}
			if group.Name == "" {
				return fmt.Errorf("%s: a custom group needs a name", label)
			}
		default:
			return fmt.Errorf("%s: unknown kind %q", label, group.Kind)
		}
		if group.Type != "" && !slices.Contains(groupTypes, group.Type) {
			return fmt.Errorf("%s: unknown type %q", label, group.Type)
		}
		if group.Name != "" {
			if err := checkName(group.Name); err != nil {
				return fmt.Errorf("%s: %w", label, err)
			}
		}
		if err := group.Options.check(); err != nil {
			return fmt.Errorf("%s: %w", label, err)
		}
		if group.Members != nil {
			if err := p.checkMembers(group); err != nil {
				return fmt.Errorf("%s: %w", label, err)
			}
		}
	}
	return nil
}

func checkName(name string) error {
	switch {
	case strings.TrimSpace(name) != name || name == "":
		return fmt.Errorf("name %q is empty or starts or ends with a space", name)
	case strings.ContainsAny(name, ",\r\n"):
		return fmt.Errorf("name %q holds a comma or a line break", name)
	case slices.Contains(reservedNames, name):
		return fmt.Errorf("name %q is mihomo's own", name)
	}
	return nil
}

func (o *GroupOptions) check() error {
	if o.Interval < 0 || o.Tolerance < 0 || o.Timeout < 0 {
		return errors.New("interval, tolerance and timeout cannot be negative")
	}
	if o.Strategy != "" && !slices.Contains(loadBalanceStrategies, o.Strategy) {
		return fmt.Errorf("unknown load-balance strategy %q", o.Strategy)
	}
	return nil
}

func (p *Plan) checkMembers(group *PlanGroup) error {
	members := group.Members
	for _, code := range members.Regions {
		if _, err := regionByCode(code); err != nil {
			return err
		}
	}
	for _, match := range []*NameMatch{members.Name, members.Exclude} {
		if match == nil {
			continue
		}
		if err := match.compile(); err != nil {
			return err
		}
	}
	for _, other := range members.Others {
		if other == group.ID {
			return errors.New("a group cannot be its own member")
		}
		if err := p.checkReference(other); err != nil {
			return err
		}
	}
	return nil
}

func (m *NameMatch) compile() error {
	pattern := m.Pattern
	switch m.Mode {
	case "keyword":
		pattern = "(?i)" + regexp2.Escape(m.Pattern)
	case "regex":
	default:
		return fmt.Errorf("unknown name match mode %q", m.Mode)
	}
	if m.Pattern == "" {
		return errors.New("a name match needs a pattern")
	}
	re, err := compilePattern(pattern)
	if err != nil {
		return fmt.Errorf("name pattern %q: %w", m.Pattern, err)
	}
	m.matcher = &nameMatcher{re: re}
	return nil
}

func (m *NameMatch) matches(name string) bool {
	return m.matcher.matches(name)
}

func (p *Plan) checkReference(target string) error {
	switch {
	case slices.Contains(outbounds, target), target == GroupProxy, target == GroupAuto, target == allRegions:
		return nil
	case strings.HasPrefix(target, regionPrefix):
		_, err := regionByCode(strings.TrimPrefix(target, regionPrefix))
		return err
	case p.group(target) != nil && p.group(target).Kind == kindCustom:
		return nil
	}
	return fmt.Errorf("unknown target %q", target)
}

func (p *Plan) checkRules() error {
	seen := map[string]bool{}
	for i := range p.Rules {
		entry := &p.Rules[i]
		if entry.ID == "" || entry.ID == FallbackEntry {
			return fmt.Errorf("rule %d needs an id other than %q", i+1, FallbackEntry)
		}
		if seen[entry.ID] {
			return fmt.Errorf("rule %q appears twice", entry.ID)
		}
		seen[entry.ID] = true
		label := fmt.Sprintf("rule %q", entry.ID)
		if err := p.checkTarget(entry.Target); err != nil {
			return fmt.Errorf("%s: %w", label, err)
		}
		if len(entry.Items) == 0 {
			return fmt.Errorf("%s has no items", label)
		}
		for j := range entry.Items {
			item := &entry.Items[j]
			if item.Type == "RULE-SET" && p.Providers[item.Value] != nil && item.Value != "" && !strings.ContainsAny(item.Value, ",\r\n") {
				continue
			}
			if err := item.check(); err != nil {
				return fmt.Errorf("%s, item %d: %w", label, j+1, err)
			}
		}
	}
	if p.Fallback == "" {
		p.Fallback = GroupProxy
	}
	if err := p.checkTarget(p.Fallback); err != nil {
		return fmt.Errorf("fallback: %w", err)
	}
	return nil
}

func (p *Plan) checkTarget(target string) error {
	switch name, isMesh := strings.CutPrefix(target, meshPrefix); {
	case target == allRegions:
		return fmt.Errorf("%q is not a target", allRegions)
	case target == EgressWarp, target == EgressVpnGate:
		return nil
	case isMesh:
		source, original, ok := strings.Cut(name, "/")
		if !ok && IsNetworkID(name) || ok && source != "" && original != "" {
			return nil
		}
		return fmt.Errorf("mesh target %q is not %q and a network id, or a subscription id, / and a name", target, meshPrefix)
	}
	return p.checkReference(target)
}

func (p *Plan) checkEgress() error {
	for _, exit := range []struct{ label, via string }{
		{"warp", p.Egress.Warp.Via}, {"vpngate", p.Egress.VpnGate.Via},
	} {
		label, via := exit.label, exit.via
		if via == "" {
			continue
		}
		if slices.Contains(outbounds, via) || via == allRegions {
			return fmt.Errorf("egress.%s.via: %q is not a group", label, via)
		}
		if err := p.checkReference(via); err != nil {
			return fmt.Errorf("egress.%s.via: %w", label, err)
		}
	}
	vpnGate := &p.Egress.VpnGate
	switch vpnGate.Mode {
	case "":
		vpnGate.Mode = VpnGatePerSite
	case VpnGatePerSite, VpnGateSingle:
	default:
		return fmt.Errorf("egress.vpngate.mode: unknown mode %q", vpnGate.Mode)
	}
	if vpnGate.Count < 0 || vpnGate.Count > MaxVpnGateServers {
		return fmt.Errorf("egress.vpngate.count: %d is not between 0 and %d", vpnGate.Count, MaxVpnGateServers)
	}
	for _, code := range vpnGate.Countries {
		if len(code) != 2 || strings.ToUpper(code) != code {
			return fmt.Errorf("egress.vpngate.countries: %q is not a country code", code)
		}
	}
	return nil
}

func (item *RuleItem) check() error {
	item.Type = strings.ToUpper(strings.TrimSpace(item.Type))
	item.Value = strings.TrimSpace(item.Value)
	if !slices.Contains(itemTypes, item.Type) {
		return fmt.Errorf("unknown rule type %q", item.Type)
	}
	switch {
	case item.Value == "":
		return errors.New("the value is empty")
	case strings.ContainsAny(item.Value, "\r\n"):
		return errors.New("the value holds a line break")
	case strings.Contains(item.Value, ",") && !slices.Contains(commaTypes, item.Type):
		return fmt.Errorf("a %s value cannot hold a comma", item.Type)
	case item.NoResolve && !slices.Contains(resolvingTypes, item.Type):
		return fmt.Errorf("no_resolve only applies to %s", strings.Join(resolvingTypes, ", "))
	}
	return nil
}

func (item *RuleItem) line(target string) string {
	line := item.Type + "," + item.Value + "," + target
	if item.NoResolve {
		line += ",no-resolve"
	}
	return line
}
