package engine

import (
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/compose"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/porttest"
)

const matchPlan = `{"version": 1, "groups": [{"id": "pass", "kind": "custom", "name": "Pass", "members": {"nodes": [{"source": "a", "name": "香港 01"}]}}],
	"rules": [
	  {"id": "web", "items": [{"type": "DOMAIN-SUFFIX", "value": "example.com"}], "target": "region:JP"},
	  {"id": "lan", "items": [{"type": "IP-CIDR", "value": "10.0.0.0/8", "no_resolve": true}], "target": "DIRECT"},
	  {"id": "tg", "items": [{"type": "GEOSITE", "value": "telegram"}], "target": "REJECT"},
	  {"id": "kr", "items": [{"type": "DOMAIN", "value": "kr.example"}], "target": "region:KR"},
	  {"id": "quic", "items": [{"type": "NETWORK", "value": "udp"}], "target": "REJECT"},
	  {"id": "local", "items": [{"type": "IP-CIDR", "value": "127.0.0.0/8"}], "target": "auto"}],
	"fallback": "proxy"}`

func TestMatchRuleOnADraft(t *testing.T) {
	engine := openEngine(t, admission.TunNone)
	draft := &admission.Profile{
		Composition: composition(matchPlan),
		Overrides:   [][]byte{[]byte("prepend-rules: ['DOMAIN,blocked.example,REJECT']\n")},
	}
	for _, test := range []struct {
		host        string
		udp         bool
		index       uint32
		entry, kind string
		chain       []string
	}{
		{"WWW.Example.com.", false, 1, "web", "DOMAIN-SUFFIX", []string{"🇯🇵 日本"}},
		{"10.1.2.3", false, 2, "lan", "IP-CIDR", []string{"DIRECT"}},
		{"api.telegram.org", false, 3, "tg", "GEOSITE", []string{"REJECT"}},
		{"kr.example", false, 4, "kr", "DOMAIN", []string{"节点选择"}},
		{"blocked.example", false, 0, "", "DOMAIN", []string{"REJECT"}},
		{"other.example", true, 5, "quic", "NETWORK", []string{"REJECT"}},
		{"localhost", false, 6, "local", "IP-CIDR", []string{"自动选择"}},
		{"other.example", false, 7, compose.FallbackEntry, "MATCH", []string{"节点选择"}},
	} {
		matched, err := engine.MatchRule(MatchRequest{Draft: draft, Host: test.host, Port: 443, UDP: test.udp})
		if err != nil {
			t.Fatalf("%s: %v", test.host, err)
		}
		rule := matched.GetRule()
		if !matched.GetMatched() || matched.GetIndex() != test.index || rule.GetEntryId() != test.entry ||
			rule.GetType() != test.kind || !slices.Equal(matched.GetChain(), test.chain) {
			t.Errorf("%s: %v", test.host, matched)
		}
	}
	if _, err := engine.MatchRule(MatchRequest{Host: "example.com"}); !errors.Is(err, ErrNotRunning) {
		t.Errorf("the running configuration while stopped: %v", err)
	}
	for _, host := range []string{"", "a b", "http://example.com"} {
		if _, err := engine.MatchRule(MatchRequest{Draft: draft, Host: host}); !errors.Is(err, ErrInvalidArgument) {
			t.Errorf("host %q: %v", host, err)
		}
	}
	nothing := &admission.Profile{Config: []byte("proxies: []\nrules: ['DOMAIN,only.example,DIRECT']\n"),
		Overrides: [][]byte{[]byte("rules: ['DOMAIN,only.example,DIRECT']\n")}}
	if matched, err := engine.MatchRule(MatchRequest{Draft: nothing, Host: "else.example"}); err != nil ||
		matched.GetMatched() || !slices.Equal(matched.GetChain(), []string{"DIRECT"}) {
		t.Errorf("no rule matched: %v, %v", matched, err)
	}
	nothing.Overrides = nil
	if matched, err := engine.MatchRule(MatchRequest{Draft: nothing, Host: "else.example"}); err != nil ||
		!matched.GetMatched() || matched.GetRule().GetType() != "MATCH" || !slices.Equal(matched.GetChain(), []string{"DIRECT"}) {
		t.Errorf("the final MATCH: %v, %v", matched, err)
	}
}

func TestRulesLeaveTheIPStackToItsSetting(t *testing.T) {
	for _, version := range []string{"ipv4", "ipv4-prefer", "ipv6-prefer"} {
		t.Run(version, func(t *testing.T) {
			engine := openEngine(t, admission.TunNone)
			profile := directProfile(porttest.Free(t), "http://127.0.0.1:9/generate_204")
			profile.Overrides = [][]byte{[]byte("mseek-ip-version: " + version)}
			if version == "ipv4" {
				profile.Overrides = append(profile.Overrides, []byte("prepend-rules: ['IP-CIDR6,::/0,REJECT,no-resolve']"))
			}
			if _, err := engine.Start(profile); err != nil {
				t.Fatal(err)
			}
			defer engine.Stop()
			if rules := mustQuery(engine.ListRules()); len(rules) != 1 || rules[0].GetType() != "MATCH" || rules[0].GetProxy() != "PROXY" {
				t.Fatalf("rules = %v", rules)
			}
			for _, draft := range []*admission.Profile{nil, &profile} {
				matched, err := engine.MatchRule(MatchRequest{Draft: draft, Host: "example.org", Port: 443})
				if err != nil || !matched.GetMatched() || matched.GetIndex() != 0 || matched.GetRule().GetType() != "MATCH" {
					t.Errorf("draft %v: %v, %v", draft != nil, matched, err)
				}
				if version != "ipv4" {
					continue
				}
				matched, err = engine.MatchRule(MatchRequest{Draft: draft, Host: "2001:db8::1", Port: 443})
				if err != nil || matched.GetMatched() || matched.GetRule() != nil || !slices.Equal(matched.GetChain(), []string{"REJECT"}) {
					t.Errorf("IPv6 with IPv4 only, draft %v: %v, %v", draft != nil, matched, err)
				}
			}
		})
	}
}

func TestMatchRuleAgreesWithConnections(t *testing.T) {
	engine := openEngine(t, admission.TunNone)
	server, release := slowTarget(t)
	port := porttest.Free(t)
	address := server.Listener.Addr().String()
	serverPort := address[strings.LastIndex(address, ":")+1:]
	plan := fmt.Sprintf(`{"version": 1, "test_url": %q, "rules": [
		{"id": "web", "items": [{"type": "DST-PORT", "value": %q}], "target": "region:JP"}],
		"fallback": "DIRECT"}`, server.URL+"/generate_204", serverPort)
	profile := admission.Profile{Composition: composition(plan), Options: admission.RunOptions{MixedPort: uint16(port)}}
	if _, err := engine.Start(profile); err != nil {
		t.Fatal(err)
	}
	defer engine.Stop()
	var portNumber uint16
	fmt.Sscan(serverPort, &portNumber)
	draft, err := engine.MatchRule(MatchRequest{Draft: &profile, Host: "127.0.0.1", Port: portNumber})
	if err != nil {
		t.Fatal(err)
	}
	running, err := engine.MatchRule(MatchRequest{Host: "127.0.0.1", Port: portNumber})
	if err != nil {
		t.Fatal(err)
	}

	done := make(chan string, 1)
	go func() {
		proxy, _ := url.Parse(fmt.Sprintf("http://127.0.0.1:%d", port))
		client := &http.Client{Transport: &http.Transport{Proxy: http.ProxyURL(proxy)}, Timeout: 10 * time.Second}
		response, err := client.Get(server.URL + "/slow")
		if err != nil {
			done <- err.Error()
			return
		}
		defer response.Body.Close()
		body, _ := io.ReadAll(response.Body)
		done <- string(body)
	}()
	var open *controlpb.Connection
	for deadline := time.Now().Add(5 * time.Second); open == nil && time.Now().Before(deadline); {
		for _, connection := range engine.Connections().GetConnections() {
			open = connection
		}
		time.Sleep(20 * time.Millisecond)
	}
	if open == nil {
		t.Fatal("no connection")
	}
	for name, matched := range map[string]*controlpb.MatchRuleResponse{"draft": draft, "running": running} {
		rule := matched.GetRule()
		if rule.GetEntryId() != open.GetRuleEntryId() || rule.GetType() != open.GetRule() ||
			rule.GetPayload() != open.GetRulePayload() || !slices.Equal(matched.GetChain(), open.GetChains()) {
			t.Errorf("%s test %v, connection %v", name, matched, open)
		}
	}
	close(release)
	if body := <-done; body != "slow" {
		t.Fatalf("body = %q", body)
	}
}
