package engine

import (
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/metacubex/mihomo/config"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/constant/features"
	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/compose"
	"github.com/ipevel/MSeek/core/internal/routingtemplate"
)

const (
	mseekTemplatePath = "../../testdata/mseek-template.yaml"
	mseekGroups       = 28
	mseekProviders    = 67
	mseekRules        = 69
	mseekMixedPort    = 7735
)

type mseekNode struct {
	name   string
	kind   C.AdapterType
	region string
}

var mseekNodes = []mseekNode{
	{"日本 01", C.Vless, "JP"}, {"日本 02", C.Vmess, "JP"}, {"日本 03", C.Trojan, "JP"}, {"日本 04", C.Vless, "JP"},
	{"香港 01", C.Shadowsocks, "HK"}, {"香港 02", C.ShadowsocksR, "HK"}, {"香港 03", C.Hysteria2, "HK"},
	{"新加坡 01", C.Tuic, "SG"}, {"新加坡 02", C.AnyTLS, "SG"}, {"新加坡 03", C.AnyTLS, "SG"},
	{"美国 01", C.Naive, "US"}, {"美国 02", C.Naive, "US"}, {"美国 03", C.Nowhere, "US"},
	{"德国 01", C.Mieru, "DE"}, {"德国 02", C.Snell, "DE"}, {"德国 03", C.Snell, "DE"},
	{"英国 01", C.Socks5, "GB"}, {"英国 02", C.Http, "GB"}, {"英国 03", C.Http, "GB"},
}

var naiveLine = regexp.MustCompile(`(?m)^  - \{"name":"([^"]+)",[^\n]*"type":"naive"[^\n]*\n`)

func mseekTemplate(t *testing.T) (source []byte, nodes []mseekNode) {
	t.Helper()
	data, err := os.ReadFile(mseekTemplatePath)
	if err != nil {
		t.Fatal(err)
	}
	if features.WithNaive {
		return data, mseekNodes
	}
	text := string(data)
	var removed []string
	for _, match := range naiveLine.FindAllStringSubmatch(text, -1) {
		name := match[1]
		text = strings.Replace(text, match[0], "", 1)
		text = strings.ReplaceAll(text, `,"`+name+`"`, "")
		if strings.Contains(text, `"`+name+`"`) {
			t.Fatalf("%s is still named after it was taken out", name)
		}
		removed = append(removed, name)
	}
	for _, node := range mseekNodes {
		if node.kind != C.Naive {
			nodes = append(nodes, node)
		} else if !slices.Contains(removed, node.name) {
			t.Fatalf("Naive node %s was not taken out", node.name)
		}
	}
	t.Logf("this build has no Naive: the template without %v", removed)
	return []byte(text), nodes
}

func nodeNames(nodes []mseekNode) []string {
	var names []string
	for _, node := range nodes {
		names = append(names, node.name)
	}
	return names
}

func TestForkMSeekTemplateReadsWhole(t *testing.T) {
	source, nodes := mseekTemplate(t)
	read, err := compose.Normalize(source, nil)
	if err != nil {
		t.Fatal(err)
	}
	if len(read.Warnings) != 0 {
		t.Fatalf("warnings: %v", read.Warnings)
	}
	if read.Template != nil || read.Base || !read.HasRules() {
		t.Fatalf("template %v, base %v, has rules %v", read.Template, read.Base, read.HasRules())
	}
	if read.Stats.Total != mseekRules || read.Stats.Dropped != 0 || !read.Stats.Match {
		t.Fatalf("rule stats = %+v", read.Stats)
	}
	profile := read.Profile
	for key, want := range map[string]int{
		"proxies": len(nodes), "proxy-groups": mseekGroups, "rules": mseekRules,
	} {
		if got := len(profile[key].([]any)); got != want {
			t.Errorf("%d %s, want %d", got, key, want)
		}
	}
	if got := len(profile["rule-providers"].(map[string]any)); got != mseekProviders {
		t.Errorf("%d rule providers, want %d", got, mseekProviders)
	}
	if profile["mixed-port"] != mseekMixedPort || profile["geodata-mode"] != true {
		t.Errorf("mixed-port %v, geodata-mode %v", profile["mixed-port"], profile["geodata-mode"])
	}
}

type mseekCase struct {
	name       string
	mode       admission.TunMode
	options    admission.RunOptions
	overrides  [][]byte
	port       int
	extraRules int
}

func TestForkMSeekTemplateIsAdmitted(t *testing.T) {
	extensionHasIPv6(t)
	source, nodes := mseekTemplate(t)
	overrides := [][]byte{
		[]byte("mixed-port: 7891\nlog-level: warning\ndns: {nameserver: [https://1.1.1.1/dns-query]}\n"),
		[]byte("prepend-rules: ['DOMAIN-SUFFIX,corp.example,DIRECT']\n"),
	}
	app := uint16(17890)
	for _, c := range []mseekCase{
		{name: "no TUN host", mode: admission.TunNone, port: mseekMixedPort},
		{name: "no TUN host, the app's port", mode: admission.TunNone, options: admission.RunOptions{MixedPort: app}, port: 17890},
		{name: "TUN off", mode: admission.TunOwned, options: admission.RunOptions{MixedPort: app}, port: 17890},
		{name: "TUN on", mode: admission.TunOwned, options: admission.RunOptions{TUN: true, MixedPort: app}, port: 17890},
		{name: "TUN on, LAN", mode: admission.TunOwned, options: admission.RunOptions{TUN: true, MixedPort: app, AllowLAN: true}, port: 17890},
		{name: "fd TUN", mode: admission.TunFD, options: admission.RunOptions{MixedPort: app}, port: 17890},
		{name: "overrides", mode: admission.TunOwned, options: admission.RunOptions{TUN: true, MixedPort: app},
			overrides: overrides, port: 17890, extraRules: 1},
		{name: "overrides, TUN off", mode: admission.TunOwned, options: admission.RunOptions{MixedPort: app},
			overrides: overrides, port: 17890, extraRules: 1},
		{name: "overrides, no app port", mode: admission.TunNone, overrides: overrides, port: 7891, extraRules: 1},
	} {
		t.Run(c.name, func(t *testing.T) {
			profile := admission.Profile{Config: source, Overrides: c.overrides, Options: c.options}
			admitted, err := admitProfile(profile, admission.Host{Tun: c.mode})
			if err != nil {
				t.Fatal(err)
			}
			t.Cleanup(func() { closeProxies(admitted.cfg) })
			checkMSeekTemplate(t, c, admitted.cfg, nodes)
		})
	}
}

func closeProxies(cfg *config.Config) {
	for _, proxy := range cfg.Proxies {
		_ = proxy.Close()
	}
}

func checkMSeekTemplate(t *testing.T, c mseekCase, cfg *config.Config, nodes []mseekNode) {
	t.Helper()
	for _, node := range nodes {
		if proxy := cfg.Proxies[node.name]; proxy == nil || proxy.Type() != node.kind {
			t.Errorf("node %s = %v, want %v", node.name, proxy, node.kind)
		}
	}
	groups := 0
	for _, proxy := range cfg.Proxies {
		if _, ok := groupOf(proxy); ok {
			groups++
		}
	}
	if groups != mseekGroups+1 {
		t.Errorf("%d groups, want %d and GLOBAL", groups, mseekGroups)
	}
	names := nodeNames(nodes)
	for group, head := range map[string][]string{
		"Proxy": {"Auto - UrlTest", "DIRECT"}, "Auto - UrlTest": nil,
		"AdBlock": {"REJECT", "DIRECT", "Proxy"}, "Others": {"Proxy", "DIRECT"},
	} {
		if got := members(t, cfg, group); !slices.Equal(got, append(head, names...)) {
			t.Errorf("%s holds %v", group, got)
		}
	}
	if auto := cfg.Proxies["Auto - UrlTest"]; auto.Type() != C.URLTest {
		t.Errorf("Auto - UrlTest is a %v", auto.Type())
	}
	if len(cfg.RuleProviders) != mseekProviders {
		t.Errorf("%d rule providers, want %d", len(cfg.RuleProviders), mseekProviders)
	}
	rules := cfg.Rules
	if len(rules) != mseekRules+c.extraRules {
		t.Fatalf("%d rules, want %d", len(rules), mseekRules+c.extraRules)
	}
	first, last := rules[c.extraRules], rules[len(rules)-1]
	if first.RuleType() != C.RuleSet || first.Payload() != "adblock" || first.Adapter() != "AdBlock" {
		t.Errorf("first rule %v,%s,%s", first.RuleType(), first.Payload(), first.Adapter())
	}
	if last.RuleType() != C.MATCH || last.Adapter() != "Others" {
		t.Errorf("last rule %v,%s", last.RuleType(), last.Adapter())
	}

	general := cfg.General
	if general.MixedPort != c.port {
		t.Errorf("mixed-port = %d, want %d", general.MixedPort, c.port)
	}
	if general.Port != 0 || general.SocksPort != 0 || general.RedirPort != 0 || general.TProxyPort != 0 || len(cfg.Listeners) != 0 {
		t.Errorf("other inbounds: port %d socks %d redir %d tproxy %d listeners %v",
			general.Port, general.SocksPort, general.RedirPort, general.TProxyPort, cfg.Listeners)
	}
	tun := c.options.TUN || c.mode == admission.TunFD
	if general.Tun.Enable != tun {
		t.Errorf("tun.enable = %v, want %v", general.Tun.Enable, tun)
	}
	if general.AllowLan != c.options.AllowLAN {
		t.Errorf("allow-lan = %v, want %v", general.AllowLan, c.options.AllowLAN)
	}
	dns := cfg.DNS
	if !dns.Enable || dns.EnhancedMode != C.DNSFakeIP || len(dns.NameServerPolicy) != 1 {
		t.Errorf("dns enable %v mode %v policy %v", dns.Enable, dns.EnhancedMode, dns.NameServerPolicy)
	}
	if c.mode != admission.TunFD && dns.FakeIPRange.String() != "198.18.0.1/16" {
		t.Errorf("fake-ip-range = %s", dns.FakeIPRange)
	}
	if !cfg.Sniffer.Enable || !cfg.Profile.StoreSelected || !cfg.Profile.StoreFakeIP {
		t.Errorf("sniffer %v, profile %+v", cfg.Sniffer.Enable, cfg.Profile)
	}
}

func TestForkMSeekTemplateKeepsItsRouting(t *testing.T) {
	source, nodes := mseekTemplate(t)
	server := serveTemplate(t)
	t.Cleanup(func() { os.RemoveAll(filepath.Join(testHome, routingtemplate.Dir)) })
	engine, err := New(Options{
		HomeDir: testHome, Tun: admission.TunNone,
		TemplateHosts: []rules.Host{{Base: server.URL, Operator: "test"}}, TemplateHTTP: server.Client(),
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { engine.Close() })

	whole, err := os.ReadFile(mseekTemplatePath)
	if err != nil {
		t.Fatal(err)
	}
	inspection, err := engine.InspectSource(whole, "剩余|到期")
	if err != nil {
		t.Fatal(err)
	}
	if !inspection.GetHasRules() || inspection.GetGroupCount() != mseekGroups ||
		inspection.GetRuleCount() != mseekRules || len(inspection.GetWarnings()) != 0 {
		t.Fatalf("inspection: has rules %v, %d groups, %d rules, warnings %v", inspection.GetHasRules(),
			inspection.GetGroupCount(), inspection.GetRuleCount(), inspection.GetWarnings())
	}
	seen := map[string]bool{}
	for _, node := range inspection.GetNodes() {
		seen[node.GetName()] = true
		if node.GetInfo() || node.GetMesh() {
			t.Errorf("%s: info %v, mesh %v", node.GetName(), node.GetInfo(), node.GetMesh())
		}
	}
	for _, node := range mseekNodes {
		if !seen[node.name] {
			t.Errorf("the inspection lacks %s", node.name)
		}
	}
	for _, node := range inspection.GetNodes() {
		i := slices.IndexFunc(mseekNodes, func(n mseekNode) bool { return n.name == node.GetName() })
		if i < 0 || node.GetType() != mseekNodes[i].kind.String() || node.GetRegion() != mseekNodes[i].region {
			t.Errorf("node %s: %s in %s", node.GetName(), node.GetType(), node.GetRegion())
		}
	}

	admitted, err := engine.admit(admission.Profile{Config: source, Options: admission.RunOptions{MixedPort: 17890}})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { closeProxies(admitted.cfg) })
	checkMSeekTemplate(t, mseekCase{port: 17890}, admitted.cfg, nodes)
}

func TestForkMSeekTemplateFeedsThePool(t *testing.T) {
	source, nodes := mseekTemplate(t)
	admitted, err := admitProfile(admission.Profile{Composition: &compose.Composition{
		Sources:    []compose.Source{{ID: "provider", Name: "Example Provider", YAML: source}},
		InfoFilter: "剩余|到期",
		Plan:       []byte(`{"version": 1}`),
	}}, noTUN)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { closeProxies(admitted.cfg) })
	var pool []string
	for _, node := range admitted.report.GetNodes() {
		i := slices.IndexFunc(nodes, func(n mseekNode) bool { return n.name == node.GetOriginalName() })
		if i < 0 || node.GetType() != nodes[i].kind.String() || node.GetRegion() != nodes[i].region {
			t.Errorf("pool node %s: %s in %s", node.GetOriginalName(), node.GetType(), node.GetRegion())
		}
		pool = append(pool, node.GetName())
	}
	if !slices.Equal(pool, nodeNames(nodes)) {
		t.Errorf("pool = %v", pool)
	}
	if forkNodeNamed(admitted.cfg, "新加坡 03") == nil {
		t.Error("AnyTLS with REALITY is not in the composed configuration")
	}
}

func forkNodeNamed(cfg *config.Config, name string) C.Proxy {
	for _, provider := range cfg.Providers {
		for _, proxy := range provider.Proxies() {
			if proxy.Name() == name {
				return proxy
			}
		}
	}
	return nil
}
