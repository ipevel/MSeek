package control

import (
	"slices"
	"testing"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/porttest"
)

const poolSource = "proxies:\n  - {name: 🇯🇵 东京 01, type: direct}\n  - {name: 剩余流量, type: direct}\n"

func compositionOf(plan string) *controlpb.Composition {
	return &controlpb.Composition{
		Sources:    []*controlpb.CompositionSource{{Id: "a", Name: "A", Yaml: poolSource}},
		InfoFilter: "剩余",
		PlanJson:   plan,
	}
}

func TestCompositionsAnswerWithTheirReport(t *testing.T) {
	dispatcher := development(t)
	port := porttest.Free(t)
	plan := `{"version": 1, "test_url": "http://127.0.0.1:1/", "rules": [
		{"id": "us", "items": [{"type": "DOMAIN", "value": "us.example"}], "target": "region:US"}]}`
	options := &controlpb.RunOptions{MixedPort: uint32(port)}

	validated := call(t, dispatcher, request(1, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_Validate{Validate: &controlpb.ValidateRequest{
			Source: &controlpb.ValidateRequest_Composition{Composition: compositionOf(plan)},
		}}
	}))
	report := validated.GetComposition()
	if report == nil {
		t.Fatalf("validate = %v", validated)
	}
	var groups []string
	for _, group := range report.GetGroups() {
		groups = append(groups, group.GetId())
	}
	if !slices.Equal(groups, []string{"proxy", "auto", "region:JP"}) || len(report.GetNodes()) != 1 {
		t.Fatalf("report = %v", report)
	}
	if warnings := report.GetWarnings(); len(warnings) != 1 || warnings[0].GetReason() != "region_empty" {
		t.Fatalf("warnings = %v", warnings)
	}

	started := call(t, dispatcher, request(2, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_Start{Start: &controlpb.StartRequest{
			Source:  &controlpb.StartRequest_Composition{Composition: compositionOf(plan)},
			Options: options,
		}}
	}))
	if started.GetComposition() == nil {
		t.Fatalf("start = %v", started)
	}
	reloaded := call(t, dispatcher, request(3, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_Reload{Reload: &controlpb.ReloadRequest{
			Source:  &controlpb.ReloadRequest_Composition{Composition: compositionOf(`{"version": 1}`)},
			Options: options,
		}}
	}))
	if reloaded.GetComposition() == nil || len(reloaded.GetComposition().GetWarnings()) != 0 {
		t.Fatalf("reload = %v", reloaded)
	}
	if plain := call(t, dispatcher, request(4, reloadRequest(profileYAML(port), nil))); plain.GetEmpty() == nil {
		t.Fatalf("reload with config_yaml = %v", plain)
	}

	broken := call(t, dispatcher, request(5, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_Reload{Reload: &controlpb.ReloadRequest{
			Source:  &controlpb.ReloadRequest_Composition{Composition: compositionOf(`{"version": 1, "fallback": "nowhere"}`)},
			Options: options,
		}}
	}))
	expectError(t, broken, 5, CodeInvalidConfig)
	if message := broken.GetError().GetMessage(); message != `plan: fallback: unknown target "nowhere"` {
		t.Errorf("message = %q", message)
	}
}

func TestRoutingMethodsOnEveryHost(t *testing.T) {
	for _, host := range []bool{true, false} {
		dispatcher := New(Options{Engine: core, HostMethods: host})
		inspected := call(t, dispatcher, request(1, func(r *controlpb.Request) {
			r.Method = &controlpb.Request_InspectSource{InspectSource: &controlpb.InspectSourceRequest{
				Yaml: poolSource, InfoFilter: "剩余",
			}}
		})).GetInspectSource()
		nodes := inspected.GetNodes()
		if len(nodes) != 2 || nodes[0].GetRegion() != "JP" || nodes[0].GetType() != "Direct" || !nodes[1].GetInfo() || inspected.GetHasRules() {
			t.Fatalf("host=%v inspection = %v", host, inspected)
		}
		broken := call(t, dispatcher, request(2, func(r *controlpb.Request) {
			r.Method = &controlpb.Request_InspectSource{InspectSource: &controlpb.InspectSourceRequest{Yaml: "proxies: 3\n"}}
		}))
		expectError(t, broken, 2, CodeInvalidConfig)
		dispatcher.Close()
	}
}

func TestPlanMethodsOnEveryHost(t *testing.T) {
	plan := `{"version": 1, "groups": [{"id": "jp", "kind": "custom", "name": "日本", "members": {"regions": ["JP"], "others": ["DIRECT"]}}],
		"rules": [{"id": "web", "items": [{"type": "DOMAIN-SUFFIX", "value": "example.com"}], "target": "jp"}]}`
	for _, host := range []bool{true, false} {
		dispatcher := New(Options{Engine: core, HostMethods: host})
		matched := call(t, dispatcher, request(2, func(r *controlpb.Request) {
			r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{
				Source: &controlpb.MatchRuleRequest_Composition{Composition: compositionOf(plan)},
				Host:   "www.example.com",
			}}
		})).GetMatchRule()
		if !matched.GetMatched() || matched.GetRule().GetEntryId() != "web" || !slices.Equal(matched.GetChain(), []string{"日本"}) {
			t.Fatalf("host=%v match = %v", host, matched)
		}
		profileMatch := call(t, dispatcher, request(3, func(r *controlpb.Request) {
			r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{
				Source:  &controlpb.MatchRuleRequest_ConfigYaml{ConfigYaml: "rules: ['DOMAIN-KEYWORD,example,REJECT']\n"},
				Host:    "example.org",
				Port:    80,
				Network: "udp",
			}}
		})).GetMatchRule()
		if profileMatch.GetRule().GetType() != "DOMAIN-KEYWORD" || profileMatch.GetRule().GetEntryId() != "" {
			t.Fatalf("host=%v match on a profile = %v", host, profileMatch)
		}

		for id, method := range map[uint64]func(*controlpb.Request){
			11: func(r *controlpb.Request) {
				r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{
					Source: &controlpb.MatchRuleRequest_Composition{Composition: compositionOf(plan)},
					Host:   "example.com", Network: "sctp",
				}}
			},
			12: func(r *controlpb.Request) {
				r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{
					Source: &controlpb.MatchRuleRequest_Composition{Composition: compositionOf(plan)},
					Host:   "example.com", Port: 70000,
				}}
			},
			15: func(r *controlpb.Request) {
				r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{
					Source: &controlpb.MatchRuleRequest_Composition{Composition: compositionOf(plan)},
					Host:   "not a host",
				}}
			},
		} {
			expectError(t, call(t, dispatcher, request(id, method)), id, CodeInvalidRequest)
		}
		for id, method := range map[uint64]func(*controlpb.Request){
			22: func(r *controlpb.Request) {
				r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{
					Source: &controlpb.MatchRuleRequest_Composition{Composition: compositionOf(`{"version": 3}`)},
					Host:   "example.com",
				}}
			},
		} {
			expectError(t, call(t, dispatcher, request(id, method)), id, CodeInvalidConfig)
		}
		expectError(t, call(t, dispatcher, request(30, func(r *controlpb.Request) {
			r.Method = &controlpb.Request_MatchRule{MatchRule: &controlpb.MatchRuleRequest{Host: "example.com"}}
		})), 30, CodeNotRunning)
		dispatcher.Close()
	}
}
