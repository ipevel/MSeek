package admission

import (
	"fmt"
	"slices"

	"github.com/ipevel/MSeek/core/internal/compose"
	"github.com/ipevel/MSeek/core/internal/controlpb"
)

var easyTierServing = []string{"enable-exit-node", "proxy-networks", "mapped-listeners", "listeners"}

const easyTierNoListener = "no-listener"

var easyTierGuard = []any{
	`(select(.type == "easytier") | .enable-exit-node) = false`,
	`(select(.type == "easytier") | .proxy-networks) = []`,
	`(select(.type == "easytier") | .mapped-listeners) = []`,
	`(select(.type == "easytier") | .listeners) = []`,
	`(select(.type == "easytier") | .no-listener) = true`,
}

type meshRestriction struct {
	name, option string
}

func restrictMesh(doc map[string]any) ([]meshRestriction, error) {
	var restricted []meshRestriction
	restrict := func(raw any, where string) error {
		if raw == nil {
			return nil
		}
		items, ok := raw.([]any)
		if !ok {
			return fmt.Errorf("%s must be a list", where)
		}
		for _, item := range items {
			proxy, ok := item.(map[string]any)
			if !ok || proxy["type"] != "easytier" {
				continue
			}
			name, _ := proxy["name"].(string)
			for _, option := range easyTierServing {
				if serving(proxy[option]) {
					restricted = append(restricted, meshRestriction{name, option})
				}
				delete(proxy, option)
			}
			if value, ok := proxy[easyTierNoListener]; ok && value != true {
				restricted = append(restricted, meshRestriction{name, easyTierNoListener})
			}
			proxy[easyTierNoListener] = true
			proxy["enable-exit-node"] = false
		}
		return nil
	}
	if err := restrict(doc["proxies"], "proxies"); err != nil {
		return nil, err
	}
	providers, _ := doc["proxy-providers"].(map[string]any)
	for name, raw := range providers {
		provider := raw.(map[string]any)
		if err := restrict(provider["payload"], "proxy-providers."+name+".payload"); err != nil {
			return nil, err
		}
		if err := guardProvider(provider, name); err != nil {
			return nil, err
		}
	}
	return restricted, nil
}

func guardProvider(provider map[string]any, name string) error {
	var override map[string]any
	switch raw := provider["override"].(type) {
	case nil:
	case map[string]any:
		override = raw
	default:
		return fmt.Errorf("proxy-providers.%s.override must be a mapping", name)
	}
	var expressions []any
	switch raw := override["override-expr"].(type) {
	case nil:
	case []any:
		expressions = raw
	default:
		return fmt.Errorf("proxy-providers.%s.override.override-expr must be a list", name)
	}
	if provider["type"] == "inline" && len(expressions) == 0 {
		return nil
	}
	if override == nil {
		override = map[string]any{}
		provider["override"] = override
	}
	override["override-expr"] = append(slices.Clone(expressions), easyTierGuard...)
	return nil
}

func serving(value any) bool {
	switch v := value.(type) {
	case nil:
		return false
	case bool:
		return v
	case []any:
		return len(v) != 0
	case string:
		return v != "" && v != "false"
	}
	return true
}

func meshWarnings(report *controlpb.CompositionReport, restricted []meshRestriction) {
	for _, r := range restricted {
		id := r.name
		for _, mesh := range report.GetMesh() {
			if mesh.GetName() == r.name {
				id = mesh.GetId()
			}
		}
		report.Warnings = append(report.Warnings, &controlpb.CompositionWarning{
			EntryId: id,
			Reason:  compose.ReasonMeshRestricted,
			Target:  r.option,
		})
	}
}
