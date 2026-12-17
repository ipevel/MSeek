package compose

import (
	"cmp"
	_ "embed"
	"fmt"
	"slices"
	"strings"

	"github.com/dlclark/regexp2"
	"go.yaml.in/yaml/v3"

	"github.com/ipevel/MSeek/core/internal/controlpb"
)

//go:embed base.yaml
var baseYAML []byte

type Composition struct {
	Sources    []Source
	InfoFilter string
	Plan       []byte
	Warp       *controlpb.WarpAccount
	VpnGate    []*controlpb.VpnGateServer
	Mesh       []*controlpb.MeshNetwork
}

func FromMessage(request *controlpb.Composition) *Composition {
	if request == nil {
		return nil
	}
	out := &Composition{
		InfoFilter: request.GetInfoFilter(),
		Plan:       []byte(request.GetPlanJson()),
		Warp:       request.GetEgress().GetWarp(),
		VpnGate:    request.GetEgress().GetVpnGate(),
		Mesh:       request.GetMesh(),
	}
	for _, source := range request.GetSources() {
		out.Sources = append(out.Sources, Source{
			ID:   source.GetId(),
			Name: source.GetName(),
			YAML: []byte(source.GetYaml()),
		})
	}
	return out
}

type Result struct {
	Config map[string]any
	Report *controlpb.CompositionReport
	Lines  []string
}

const (
	ReasonRegionEmpty       = "region_empty"
	ReasonGroupEmpty        = "group_empty"
	ReasonEgressUnavailable = "egress_unavailable"
	ReasonMeshMissing       = "mesh_missing"
	ReasonViaEmpty          = "via_empty"
	ReasonMeshRestricted    = "mesh_restricted"

	providerPrefix = "pool:"
	compatible     = "COMPATIBLE"
)

type group struct {
	id     string
	name   string
	kind   controlpb.GroupKind
	region string
	plan   *PlanGroup
	nodes  []*node
	others []string
}

func (g *group) empty() bool { return len(g.nodes) == 0 && len(g.others) == 0 }

type composer struct {
	warnings    []*controlpb.CompositionWarning
	plan        *Plan
	sources     []Source
	pool        []*node
	groups      []*group
	byID        map[string]*group
	mesh        []*node
	meshByID    map[string]*node
	warp        *controlpb.WarpAccount
	warpUsed    bool
	vpnGate     []*controlpb.VpnGateServer
	vpnGateUsed bool
	share       bool
}

func newComposer(composition Composition) (*composer, error) {
	plan, err := ParsePlan(composition.Plan)
	if err != nil {
		return nil, fmt.Errorf("plan: %w", err)
	}
	filter, err := newInfoFilter(composition.InfoFilter)
	if err != nil {
		return nil, err
	}
	if err := checkSources(composition.Sources); err != nil {
		return nil, err
	}
	if err := checkVpnGate(composition.VpnGate); err != nil {
		return nil, fmt.Errorf("vpngate: %w", err)
	}
	c := &composer{
		plan:     plan,
		sources:  composition.Sources,
		byID:     map[string]*group{},
		meshByID: map[string]*node{},
		warp:     composition.Warp,
		vpnGate:  composition.VpnGate,
	}
	taken, err := c.groupNames()
	if err != nil {
		return nil, fmt.Errorf("plan: %w", err)
	}
	if c.mesh, err = networkNodes(composition.Mesh, taken); err != nil {
		return nil, err
	}
	pool, mesh, err := buildPool(composition.Sources, filter, taken)
	if err != nil {
		return nil, err
	}
	if filter != nil && filter.timedOut {
		c.warnings = append(c.warnings, &controlpb.CompositionWarning{Reason: "info filter timed out"})
	}
	c.pool, c.mesh = pool, append(c.mesh, mesh...)
	for _, n := range c.mesh {
		c.meshByID[n.id] = n
	}
	c.layOutGroups()
	for _, g := range c.groups {
		if g.kind != controlpb.GroupKind_GROUP_KIND_REGION {
			c.resolveMembers(g)
		}
	}
	return c, nil
}

func Compose(composition Composition) (*Result, error) {
	return assemble(composition, false)
}

func ComposeIOS(composition Composition) (*Result, error) {
	composition.VpnGate = nil
	return assemble(composition, true)
}

func assemble(composition Composition, static bool) (*Result, error) {
	c, err := newComposer(composition)
	if err != nil {
		return nil, err
	}
	var config map[string]any
	if err := yaml.Unmarshal(baseYAML, &config); err != nil {
		return nil, fmt.Errorf("base section: %w", err)
	}
	result := &Result{Config: config, Report: &controlpb.CompositionReport{Warnings: c.warnings}}
	if static {
		c.mesh = slices.DeleteFunc(c.mesh, func(network *node) bool {
			if network.kind == adapterTypes["tailscale"] {
				return false
			}
			delete(c.meshByID, network.id)
			result.Report.Warnings = append(result.Report.Warnings, &controlpb.CompositionWarning{
				Target: network.id, Reason: network.kind + ": not supported on this platform",
			})
			return true
		})
	} else {
		config["proxy-providers"] = c.providers()
	}
	config["proxy-groups"] = c.groupConfigs(result.Report, static)
	config["rules"] = c.rules(result)
	if len(c.plan.Providers) > 0 {
		config["rule-providers"] = c.plan.Providers
	}
	var proxies []any
	listed := make(map[*node]bool)
	for _, g := range c.groups {
		if g.ordered() {
			for _, n := range g.nodes {
				listed[n] = true
			}
		}
	}
	for _, member := range c.pool {
		if static || listed[member] {
			proxies = append(proxies, member.mapping)
		}
	}
	for _, n := range c.mesh {
		outbound := &controlpb.MeshOutbound{Id: n.id, Name: n.name, Type: n.kind}
		if n.source >= 0 {
			outbound.SourceId = c.sources[n.source].ID
		} else if via := c.networkVia(n, result.Report); via != "" {
			n.mapping["dialer-proxy"] = via
		}
		proxies = append(proxies, n.mapping)
		result.Report.Mesh = append(result.Report.Mesh, outbound)
	}
	if c.warpUsed {
		outbound, err := c.warpOutbound(result.Report)
		if err != nil {
			return nil, fmt.Errorf("warp account: %w", err)
		}
		proxies = append(proxies, outbound)
	}
	if c.vpnGateUsed {
		outbounds, group := c.vpnGateExit(result.Report)
		proxies = append(proxies, outbounds...)
		config["proxy-groups"] = append(config["proxy-groups"].([]any), group)
	}
	if len(proxies) != 0 {
		config["proxies"] = proxies
	}
	for _, n := range c.pool {
		result.Report.Nodes = append(result.Report.Nodes, c.poolNode(n))
	}
	return result, nil
}

func (c *composer) poolNode(n *node) *controlpb.PoolNode {
	return &controlpb.PoolNode{
		Name:         n.name,
		OriginalName: n.original,
		SourceId:     c.sources[n.source].ID,
		Type:         n.kind,
		Region:       n.region,
	}
}

func checkSources(sources []Source) error {
	seen := map[string]bool{}
	for _, source := range sources {
		switch {
		case source.ID == "":
			return fmt.Errorf("subscription %q has no id", source.Name)
		case seen[source.ID]:
			return fmt.Errorf("subscription id %q appears twice", source.ID)
		case strings.TrimSpace(source.Name) == "":
			return fmt.Errorf("subscription %q has no name", source.ID)
		}
		seen[source.ID] = true
	}
	return nil
}

func builtinName(id, locale string) string {
	names := map[string][2]string{GroupProxy: {"节点选择", "Proxy"}, GroupAuto: {"自动选择", "Auto"}}
	if locale == localeEN {
		return names[id][1]
	}
	return names[id][0]
}

func regionCode(id string) string { return strings.TrimPrefix(id, regionPrefix) }

func (c *composer) groupNames() (map[string]bool, error) {
	taken := map[string]bool{}
	for _, name := range reservedNames {
		taken[name] = true
	}
	taken[warpName(c.plan.Locale)] = true
	taken[vpnGateName(c.plan.Locale)] = true
	for _, server := range c.vpnGate {
		taken[vpnGateServerName(server)] = true
	}
	claim := func(id, name string) error {
		if taken[name] {
			return fmt.Errorf("group %q: the name %q is taken", id, name)
		}
		if strings.HasPrefix(name, providerPrefix) {
			return fmt.Errorf("group %q: names starting with %q are the subscriptions'", id, providerPrefix)
		}
		taken[name] = true
		return nil
	}
	for _, id := range []string{GroupProxy, GroupAuto} {
		if err := claim(id, c.name(id)); err != nil {
			return nil, err
		}
	}
	for _, region := range Regions {
		id := regionPrefix + region.Code
		if err := claim(id, c.name(id)); err != nil {
			return nil, err
		}
	}
	for i := range c.plan.Groups {
		if planned := &c.plan.Groups[i]; planned.Kind == kindCustom {
			if err := claim(planned.ID, planned.Name); err != nil {
				return nil, err
			}
		}
	}
	return taken, nil
}

func (c *composer) name(id string) string {
	if planned := c.plan.group(id); planned != nil && planned.Name != "" {
		return planned.Name
	}
	if strings.HasPrefix(id, regionPrefix) {
		region, _ := regionByCode(regionCode(id))
		return region.groupName(c.plan.Locale)
	}
	return builtinName(id, c.plan.Locale)
}

func (c *composer) layOutGroups() {
	add := func(g *group) {
		c.groups = append(c.groups, g)
		c.byID[g.id] = g
	}
	defaults := map[string]*PlanGroup{
		GroupProxy: {ID: GroupProxy, Kind: kindBuiltin, Type: "select",
			Members: &Members{Others: []string{GroupAuto, allRegions, "DIRECT"}}},
		GroupAuto: {ID: GroupAuto, Kind: kindBuiltin, Type: "url-test", Members: &Members{All: true}},
	}
	for _, id := range []string{GroupProxy, GroupAuto} {
		planned := c.plan.group(id)
		if planned == nil {
			planned = defaults[id]
		}
		if planned.Type == "" {
			planned.Type = defaults[id].Type
		}
		if planned.Members == nil {
			planned.Members = defaults[id].Members
		}
		add(&group{id: id, name: c.name(id), kind: controlpb.GroupKind_GROUP_KIND_BUILTIN, plan: planned})
	}
	for _, region := range Regions {
		var nodes []*node
		for _, n := range c.pool {
			if n.region == region.Code {
				nodes = append(nodes, n)
			}
		}
		if len(nodes) == 0 {
			continue
		}
		id := regionPrefix + region.Code
		planned := c.plan.group(id)
		if planned == nil {
			planned = &PlanGroup{ID: id, Kind: kindRegion}
		}
		if planned.Type == "" {
			planned.Type = "url-test"
		}
		add(&group{id: id, name: c.name(id), kind: controlpb.GroupKind_GROUP_KIND_REGION,
			region: region.Code, plan: planned, nodes: nodes})
	}
	for i := range c.plan.Groups {
		planned := &c.plan.Groups[i]
		if planned.Kind != kindCustom {
			continue
		}
		if planned.Type == "" {
			planned.Type = "select"
		}
		if planned.Members == nil {
			planned.Members = &Members{}
		}
		add(&group{id: planned.ID, name: planned.Name, kind: controlpb.GroupKind_GROUP_KIND_CUSTOM, plan: planned})
	}
}

func (c *composer) resolveMembers(g *group) {
	members := g.plan.Members
	chosen := make([]bool, len(c.pool))
	for i, n := range c.pool {
		source := c.sources[n.source].ID
		if members.All || slices.Contains(members.Regions, n.region) ||
			slices.Contains(members.Sources, source) ||
			(members.Name != nil && members.Name.matches(n.original)) {
			chosen[i] = !(members.Exclude != nil && members.Exclude.matches(n.original))
		}
	}
	for _, match := range []*NameMatch{members.Name, members.Exclude} {
		if match != nil && match.matcher.timedOut {
			c.warnings = append(c.warnings, &controlpb.CompositionWarning{Target: g.id, Reason: "name pattern timed out"})
		}
	}
	for _, ref := range members.Nodes {
		for i, n := range c.pool {
			if c.sources[n.source].ID == ref.Source && n.original == ref.Name {
				chosen[i] = true
			}
		}
	}
	for i, n := range c.pool {
		if chosen[i] {
			g.nodes = append(g.nodes, n)
		}
	}
	add := func(name string) {
		if !slices.Contains(g.others, name) {
			g.others = append(g.others, name)
		}
	}
	for _, other := range members.Others {
		switch {
		case other == allRegions:
			for _, candidate := range c.groups {
				if candidate.kind == controlpb.GroupKind_GROUP_KIND_REGION {
					add(candidate.name)
				}
			}
		case slices.Contains(outbounds, other):
			add(other)
		default:
			if member, ok := c.byID[other]; ok {
				add(member.name)
			}
		}
	}
}

func providerName(source Source) string { return providerPrefix + source.ID }

func (c *composer) providers() map[string]any {
	providers := map[string]any{}
	for index, source := range c.sources {
		var payload []any
		for _, n := range c.pool {
			if n.source == index {
				payload = append(payload, n.mapping)
			}
		}
		if len(payload) != 0 {
			providers[providerName(source)] = map[string]any{"type": "inline", "payload": payload}
		}
	}
	return providers
}

func exactFilter(nodes []*node) string {
	names := make([]string, len(nodes))
	for i, n := range nodes {
		names[i] = strings.ReplaceAll(regexp2.Escape(n.name), "`", `\x60`)
	}
	return "^(?:" + strings.Join(names, "|") + ")$"
}

func (g *group) ordered() bool {
	return g.plan.Members != nil && len(g.plan.Members.NodeOrder) != 0
}

func (g *group) orderedNames() []string {
	remaining := make(map[string][]string)
	for _, n := range g.nodes {
		remaining[n.original] = append(remaining[n.original], n.name)
	}
	slots := make([][]string, len(g.others)+1)
	last := 0
	for _, pos := range g.plan.Members.NodeOrder {
		last = min(max(pos.After, 0), len(g.others))
		slots[last] = append(slots[last], remaining[pos.Name]...)
		delete(remaining, pos.Name)
	}
	for _, n := range g.nodes {
		if _, ok := remaining[n.original]; ok {
			slots[last] = append(slots[last], n.name)
		}
	}
	names := make([]string, 0, len(g.nodes)+len(g.others))
	for i, other := range g.others {
		names = append(names, slots[i]...)
		names = append(names, other)
	}
	return append(names, slots[len(g.others)]...)
}

func (c *composer) groupConfigs(report *controlpb.CompositionReport, static bool) []any {
	configs := make([]any, 0, len(c.groups))
	for _, g := range c.groups {
		config := map[string]any{"name": g.name, "type": g.plan.Type}
		if len(g.others) != 0 {
			config["proxies"] = slices.Clone(g.others)
		}
		if g.ordered() {
			config["proxies"] = g.orderedNames()
		} else if static && len(g.nodes) != 0 {
			members := slices.Clone(g.others)
			for _, member := range g.nodes {
				members = append(members, member.name)
			}
			config["proxies"] = members
		} else if len(g.nodes) != 0 {
			var use []any
			for index, source := range c.sources {
				if slices.ContainsFunc(g.nodes, func(n *node) bool { return n.source == index }) {
					use = append(use, providerName(source))
				}
			}
			config["use"] = use
			if len(g.nodes) != len(c.pool) {
				config["filter"] = exactFilter(g.nodes)
			}
		}
		if g.empty() {
			config["proxies"] = []any{compatible}
		}
		if g.plan.Hidden {
			config["hidden"] = true
		}
		c.applyOptions(config, g.plan)
		configs = append(configs, config)
		composed := &controlpb.ComposedGroup{
			Id:        g.id,
			Name:      g.name,
			Kind:      g.kind,
			Region:    g.region,
			NodeCount: uint32(len(g.nodes)),
		}
		report.Groups = append(report.Groups, composed)
	}
	return configs
}

func (c *composer) applyOptions(config map[string]any, planned *PlanGroup) {
	options := planned.Options
	if url := cmp.Or(options.URL, c.plan.TestURL); url != "" {
		config["url"] = url
	}
	if options.Interval > 0 {
		config["interval"] = options.Interval
	}
	if options.Tolerance > 0 && planned.Type == "url-test" {
		config["tolerance"] = options.Tolerance
	}
	if options.Timeout > 0 {
		config["timeout"] = options.Timeout
	}
	if options.Lazy != nil {
		config["lazy"] = *options.Lazy
	}
	if options.Strategy != "" && planned.Type == "load-balance" {
		config["strategy"] = options.Strategy
	}
}

func (c *composer) target(entryID, target string, report *controlpb.CompositionReport) string {
	if slices.Contains(outbounds, target) {
		return target
	}
	reject := func(reason string) string {
		report.Warnings = append(report.Warnings, &controlpb.CompositionWarning{
			EntryId: entryID,
			Reason:  reason,
			Target:  target,
		})
		return "REJECT"
	}
	if target == EgressWarp {
		switch {
		case c.share:
		case c.warp == nil:
			return reject(ReasonEgressUnavailable)
		default:
			c.warpUsed = true
		}
		return warpName(c.plan.Locale)
	}
	if target == EgressVpnGate {
		switch {
		case c.share:
		case len(c.vpnGate) == 0:
			return reject(ReasonEgressUnavailable)
		default:
			c.vpnGateUsed = true
		}
		return vpnGateName(c.plan.Locale)
	}
	if strings.HasPrefix(target, meshPrefix) {
		n, ok := c.meshByID[target]
		if !ok {
			return reject(ReasonMeshMissing)
		}
		return n.name
	}
	g, ok := c.byID[target]
	reason := ""
	switch {
	case !ok && strings.HasPrefix(target, regionPrefix):
		reason = ReasonRegionEmpty
	case !ok, g.empty():
		reason = ReasonGroupEmpty
	}
	if reason == "" {
		return g.name
	}
	report.Warnings = append(report.Warnings, &controlpb.CompositionWarning{
		EntryId: entryID,
		Reason:  reason,
		Target:  target,
	})
	return c.byID[GroupProxy].name
}

func (c *composer) rules(result *Result) []any {
	var rules []any
	add := func(entryID, kind, payload, target, line string) {
		rules = append(rules, line)
		result.Lines = append(result.Lines, line)
		result.Report.Rules = append(result.Report.Rules, &controlpb.Rule{
			Type:    kind,
			Payload: payload,
			Proxy:   target,
			EntryId: entryID,
		})
	}
	for i := range c.plan.Rules {
		entry := &c.plan.Rules[i]
		if !entry.enabled() {
			continue
		}
		target := c.target(entry.ID, entry.Target, result.Report)
		for _, item := range entry.Items {
			add(entry.ID, item.Type, item.Value, target, item.line(target))
		}
	}
	fallback := c.target(FallbackEntry, c.plan.Fallback, result.Report)
	add(FallbackEntry, "MATCH", "", fallback, "MATCH,"+fallback)
	return rules
}
