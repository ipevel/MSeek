package compose

import (
	"context"
	"errors"
	"fmt"
	"maps"

	"github.com/openweir/subconv"
	"github.com/openweir/subconv/rules"
	"go.yaml.in/yaml/v3"
)

type Normalized struct {
	Profile  map[string]any
	Format   subconv.Format
	Warnings []subconv.Warning
	Stats    subconv.RuleStats
	Template *subconv.TemplateUse
	Rules    any
	Base     bool
}

func (n *Normalized) HasRules() bool {
	rules, _ := n.Profile["rules"].([]any)
	return len(rules) > 0 && (n.Stats.Total > 0 || n.Template != nil)
}

var (
	convertedParts = []string{"proxies", "proxy-providers", "proxy-groups", "rule-providers", "rules"}
	legacyParts    = []string{"Proxy", "Proxy Group", "Rule"}
	routingParts   = []string{"proxy-groups", "rule-providers", "rules"}
)

func Normalize(data []byte, template *rules.Client) (*Normalized, error) {
	result, err := convert(data, template)
	var original map[string]any
	switch {
	case err == nil:
		if result.Format == subconv.FormatClash || result.Format == subconv.FormatStash {
			original = mapping(data)
		}
	default:
		original = routingOnly(data, err)
		if original == nil {
			return nil, readError(err)
		}
		withProxies := maps.Clone(original)
		withProxies["proxies"] = []any{}
		encoded, marshalErr := yaml.Marshal(withProxies)
		if marshalErr != nil {
			return nil, marshalErr
		}
		if result, err = convert(encoded, template); err != nil {
			return nil, readError(err)
		}
	}
	if len(result.Proxies) == 0 && len(result.ProxyProviders) == 0 && len(result.Groups) == 0 &&
		len(result.Rules) == 0 && len(result.Warnings) > 0 {
		first := result.Warnings[0]
		return nil, fmt.Errorf("nothing in the subscription could be read: %s: %s", first.Code, first.Detail)
	}
	parts, err := result.YAML()
	if err != nil {
		return nil, err
	}
	var fragment map[string]any
	if err := yaml.Unmarshal(parts, &fragment); err != nil {
		return nil, fmt.Errorf("the converted subscription: %w", err)
	}
	profile := original
	if profile == nil {
		if err := yaml.Unmarshal(baseYAML, &profile); err != nil {
			return nil, fmt.Errorf("base section: %w", err)
		}
	} else {
		profile = maps.Clone(profile)
		for _, keys := range [][]string{convertedParts, legacyParts} {
			for _, key := range keys {
				delete(profile, key)
			}
		}
	}
	maps.Copy(profile, fragment)
	if _, ok := profile["proxies"]; !ok {
		profile["proxies"] = []any{}
	}
	out := &Normalized{
		Profile: profile, Format: result.Format, Warnings: result.Warnings, Stats: result.RuleStats,
		Template: result.Template, Base: original == nil,
	}
	if original != nil && result.Template == nil {
		out.Rules = original["rules"]
	}
	return out, nil
}

func convert(data []byte, template *rules.Client) (*subconv.Result, error) {
	if template == nil {
		return subconv.Convert(data)
	}
	return subconv.Build(context.Background(), data, subconv.Options{Rules: subconv.RulesAuto, Client: template})
}

func mapping(data []byte) map[string]any {
	var doc map[string]any
	if yaml.Unmarshal(data, &doc) != nil {
		return nil
	}
	return doc
}

func routingOnly(data []byte, err error) map[string]any {
	if errors.Is(err, subconv.ErrEmpty) || errors.Is(err, subconv.ErrWebPage) {
		return nil
	}
	doc := mapping(data)
	for _, key := range routingParts {
		if _, ok := doc[key]; ok {
			return doc
		}
	}
	return nil
}

func readError(err error) error {
	switch {
	case errors.Is(err, subconv.ErrEmpty):
		return errors.New("the subscription is empty")
	case errors.Is(err, subconv.ErrWebPage), errors.Is(err, subconv.ErrMessage):
		return err
	case errors.Is(err, subconv.ErrUnknownFormat):
		return errors.New("neither a mihomo profile nor share links, nor another subscription format the core reads")
	}
	return fmt.Errorf("the subscription: %w", err)
}
