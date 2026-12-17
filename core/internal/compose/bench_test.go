package compose

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"
)

func airport(nodes, rules int) []byte {
	regions := []string{"🇭🇰 香港", "🇯🇵 日本", "🇸🇬 新加坡", "🇺🇸 美国"}
	names := make([]string, nodes)
	var b strings.Builder
	b.WriteString("proxies:\n")
	for n := range names {
		names[n] = fmt.Sprintf("%s %02d", regions[n%len(regions)], n/len(regions)+1)
		fmt.Fprintf(&b, "  - {name: %q, type: http, server: 127.0.0.1, port: %d}\n", names[n], 10000+n)
	}
	members := `"` + strings.Join(names, `", "`) + `"`
	fmt.Fprintf(&b, "proxy-groups:\n  - {name: 节点选择, type: select, proxies: [自动选择, %s, DIRECT]}\n", members)
	fmt.Fprintf(&b, "  - {name: 自动选择, type: url-test, proxies: [%s]}\n", members)
	b.WriteString("  - {name: 流媒体, type: select, proxies: [节点选择, 自动选择]}\n")
	b.WriteString("  - {name: 广告拦截, type: select, proxies: [REJECT, DIRECT]}\n")
	b.WriteString("rules:\n")
	targets := []string{"节点选择", "流媒体", "DIRECT", "广告拦截"}
	for n := range rules {
		target := targets[n/9%len(targets)]
		switch n % 6 {
		case 0, 1:
			fmt.Fprintf(&b, "  - DOMAIN-SUFFIX,site%d.example,%s\n", n, target)
		case 2:
			fmt.Fprintf(&b, "  - DOMAIN-KEYWORD,word%d,%s\n", n, target)
		case 3:
			fmt.Fprintf(&b, "  - IP-CIDR,10.%d.%d.0/24,%s,no-resolve\n", n/256%256, n%256, target)
		case 4:
			fmt.Fprintf(&b, "  - DST-PORT,%d,%s\n", 1000+n, target)
		default:
			fmt.Fprintf(&b, "  - PROCESS-NAME,app%d,%s\n", n, target)
		}
	}
	b.WriteString("  - MATCH,节点选择\n")
	return []byte(b.String())
}

var sizes = []struct {
	name         string
	nodes, rules int
}{{"rules=400", 40, 400}, {"rules=4000", 200, 4000}}

func BenchmarkInspect(b *testing.B) {
	for _, size := range sizes {
		data := airport(size.nodes, size.rules)
		b.Run(size.name, func(b *testing.B) {
			b.ReportAllocs()
			for b.Loop() {
				if _, err := Inspect(data, "", nil); err != nil {
					b.Fatal(err)
				}
			}
		})
	}
}

func BenchmarkCompose(b *testing.B) {
	for _, size := range sizes {
		data := airport(size.nodes, size.rules)
		plan := Plan{Version: 1}
		for i := range size.rules {
			item := RuleItem{Type: "DOMAIN-SUFFIX", Value: fmt.Sprintf("site%d.example", i)}
			plan.Rules = append(plan.Rules, RuleEntry{ID: fmt.Sprintf("r%d", i), Items: []RuleItem{item}, Target: GroupProxy})
		}
		encoded, err := json.Marshal(plan)
		if err != nil {
			b.Fatal(err)
		}
		composition := Composition{
			Sources: []Source{{ID: "s", Name: "airport", YAML: data}},
			Plan:    encoded,
		}
		b.Run(size.name, func(b *testing.B) {
			b.ReportAllocs()
			for b.Loop() {
				if _, err := Compose(composition); err != nil {
					b.Fatal(err)
				}
			}
		})
	}
}

func BenchmarkComposeRepeatedNames(b *testing.B) {
	data := airport(200, 0)
	composition := Composition{Plan: []byte(`{"version":1}`)}
	for i := range 4 {
		id := fmt.Sprint(i)
		composition.Sources = append(composition.Sources, Source{ID: id, Name: id, YAML: data})
	}
	for b.Loop() {
		if _, err := Compose(composition); err != nil {
			b.Fatal(err)
		}
	}
}
