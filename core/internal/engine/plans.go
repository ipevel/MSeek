package engine

import (
	"context"
	"fmt"
	"net/netip"
	"slices"
	"strings"

	"github.com/metacubex/mihomo/component/resolver"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/listener"
	T "github.com/metacubex/mihomo/tunnel"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/compose"
	"github.com/ipevel/MSeek/core/internal/controlpb"
)

func (e *Engine) InspectSource(source []byte, infoFilter string) (*controlpb.InspectSourceResponse, error) {
	e.template.Refresh()
	inspection, err := compose.Inspect(source, infoFilter, e.template.Client())
	if err != nil {
		return nil, invalidConfig(err)
	}
	return inspection, nil
}

func (e *Engine) draft(profile admission.Profile) (*admittedConfig, error) {
	e.lifecycle.Lock()
	defer e.lifecycle.Unlock()
	if err := e.checkOpen(); err != nil {
		return nil, err
	}
	return e.admit(profile)
}

type MatchRequest struct {
	Draft *admission.Profile
	Host  string
	Port  uint16
	UDP   bool
}

func (e *Engine) MatchRule(request MatchRequest) (*controlpb.MatchRuleResponse, error) {
	host := strings.TrimSuffix(strings.ToLower(strings.TrimSpace(request.Host)), ".")
	if host == "" || strings.ContainsAny(host, " /,") {
		return nil, fmt.Errorf("%w: %q is neither a domain nor an IP address", ErrInvalidArgument, request.Host)
	}
	var (
		rules   []C.Rule
		proxies map[string]C.Proxy
		entries *ruleEntries
		ipStack int
	)
	if request.Draft == nil {
		e.lifecycle.RLock()
		defer e.lifecycle.RUnlock()
		if !e.running() {
			return nil, ErrNotRunning
		}
		rules, proxies = T.Rules(), T.Proxies()
		entries, ipStack = e.ruleEntries()
	} else {
		admitted, err := e.draft(*request.Draft)
		if err != nil {
			return nil, err
		}
		rules, proxies, entries, ipStack = admitted.cfg.Rules, admitted.cfg.Proxies, admitted.entries, admitted.ipStack
		e.lifecycle.RLock()
		defer e.lifecycle.RUnlock()
	}
	metadata := &C.Metadata{NetWork: C.TCP, Type: C.HTTPS, DstPort: request.Port}
	if request.UDP {
		metadata.NetWork = C.UDP
	}
	if listener.GetTunConf().Enable {
		metadata.Type = C.TUN
	}
	if ip, err := netip.ParseAddr(host); err == nil {
		metadata.DstIP = ip.Unmap()
	} else {
		metadata.Host = host
	}
	out := &controlpb.MatchRuleResponse{}
	index, rule := matchRules(rules, proxies, metadata, out)
	if rule == nil {
		out.Chain = []string{"DIRECT"}
		return out, nil
	}
	if index < ipStack {
		out.Chain = e.chain(rule.Adapter(), metadata)
		return out, nil
	}
	out.Matched = true
	out.Index = uint32(index - ipStack)
	out.Rule = &controlpb.Rule{
		Type:    ruleKeyword(rule.RuleType().String()),
		Payload: rule.Payload(),
		Proxy:   rule.Adapter(),
		EntryId: entries.index(index),
	}
	out.Chain = e.chain(rule.Adapter(), metadata)
	return out, nil
}

func matchRules(rules []C.Rule, proxies map[string]C.Proxy, metadata *C.Metadata, out *controlpb.MatchRuleResponse) (int, C.Rule) {
	resolved := false
	if node, ok := resolver.DefaultHosts.Load().Search(metadata.Host, false); ok {
		metadata.DstIP, _ = node.RandIP()
		resolved = true
	}
	helper := C.RuleMatchHelper{
		ResolveIP: func() {
			if resolved || metadata.Host == "" || metadata.Resolved() {
				return
			}
			resolved = true
			ctx, cancel := context.WithTimeout(context.Background(), resolver.DefaultDNSTimeout)
			defer cancel()
			if ip, err := resolver.ResolveIP(ctx, metadata.Host); err == nil {
				metadata.DstIP = ip
				out.ResolvedIp = ip.String()
			}
		},
		CheckPassRule: func(name string) bool {
			for proxy := proxies[name]; proxy != nil; proxy = proxy.Unwrap(metadata, false) {
				if proxy.Type() == C.PassRule {
					return true
				}
			}
			return false
		},
	}
next:
	for i, rule := range rules {
		matched, name := rule.Match(metadata, helper)
		if !matched {
			continue
		}
		adapter, ok := proxies[name]
		if !ok {
			continue
		}
		for proxy := adapter; proxy != nil; proxy = proxy.Unwrap(metadata, false) {
			if proxy.Type() == C.Pass {
				continue next
			}
		}
		if metadata.NetWork == C.UDP && !adapter.SupportUDP() {
			continue
		}
		return i, rule
	}
	return 0, nil
}

func (e *Engine) chain(target string, metadata *C.Metadata) []string {
	proxy, ok := T.Proxies()[target]
	if !ok || !e.running() && !slices.Contains([]string{"DIRECT", "REJECT", "REJECT-DROP"}, target) {
		return []string{target}
	}
	var chain []string
	for ; proxy != nil; proxy = proxy.Unwrap(metadata, false) {
		chain = append(chain, proxy.Name())
	}
	slices.Reverse(chain)
	return chain
}
