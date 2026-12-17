package compose

import (
	"slices"
	"testing"
)

func TestExtractedMemberOrder(t *testing.T) {
	input := Composition{Sources: []Source{{ID: "a", Name: "A", YAML: []byte(`
proxies:
  - {name: second, type: http, server: b.example, port: 2}
  - {name: first, type: http, server: a.example, port: 1}
  - {name: HK01, type: http, server: c.example, port: 3}
`)}}, Plan: []byte(`{"version":1,"groups":[
    {"id":"Route","kind":"custom","name":"Route","members":{"regions":["ZZ"],"others":["REJECT"],
      "node_order":[{"name":"first","after":0},{"name":"second","after":0}]}},
    {"id":"GroupA","kind":"custom","name":"GroupA","members":{"others":["DIRECT"]}},
    {"id":"Split","kind":"custom","name":"Split","members":{"all":true,"others":["GroupA","DIRECT"],
      "node_order":[{"name":"first","after":0},{"name":"second","after":1}]}},
    {"id":"Mixed","kind":"custom","name":"Mixed","members":{"regions":["HK"],"others":["GroupA","DIRECT"],
      "node_order":[{"name":"HK01","after":1}]}}
    ]}`)}
	for _, compose := range []func(Composition) (*Result, error){Compose, ComposeIOS} {
		result, err := compose(input)
		if err != nil {
			t.Fatal(err)
		}
		if len(result.Config["proxies"].([]any)) != 3 {
			t.Fatal("expected each node once")
		}
		for name, want := range map[string][]string{
			"Route": {"first", "second", "REJECT"},
			"Mixed": {"GroupA", "HK01", "DIRECT"},
			"Split": {"first", "GroupA", "second", "HK01", "DIRECT"},
		} {
			group := groupConfig(t, result, name)
			if group["use"] != nil || !slices.Equal(group["proxies"].([]string), want) {
				t.Errorf("%s = %v, want %v", name, group, want)
			}
		}
	}
}
