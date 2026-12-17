package admission

import (
	"errors"
	"fmt"
	"net"
	"net/url"
	"slices"
	"strings"

	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/constant/features"

	"github.com/ipevel/MSeek/core/internal/tunclean"
)

const loopback = "127.0.0.1"

var systemListenerTypes = map[string]bool{"tun": true, "redir": true, "tproxy": true}

func section(doc map[string]any, key string) map[string]any {
	if existing, ok := doc[key].(map[string]any); ok {
		return existing
	}
	created := map[string]any{}
	doc[key] = created
	return created
}

func patchNoTUN(doc map[string]any, options RunOptions) error {
	doc["tun"] = map[string]any{
		"enable":                false,
		"auto-route":            false,
		"auto-redirect":         false,
		"auto-detect-interface": false,
		"strict-route":          false,
	}
	doc["redir-port"] = 0
	doc["tproxy-port"] = 0
	setMixedPort(doc, options)
	return restrictToLoopback(doc)
}

func patchOwnedTUN(doc map[string]any, options RunOptions, pins tunclean.Pins) error {
	tun := section(doc, "tun")
	tun["enable"] = options.TUN
	tun["auto-route"] = true
	tun["auto-detect-interface"] = true
	tun["strict-route"] = true
	tun["auto-redirect"] = false
	tun["file-descriptor"] = 0
	if options.Stack != "" {
		tun["stack"] = options.Stack
	}
	if pinned(pins) {
		pinTun(doc, tun, pins)
	}
	if options.TUN {
		section(doc, "dns")["enable"] = true
		doc["ipv6"] = true
		tun["inet6-address"] = []any{FDNetwork.Inet6.String()}
		tun["inet6-route-address"] = []any{"::/0"}
		delete(tun, "inet6-route-exclude-address")
	}
	setMixedPort(doc, options)
	if options.AllowLAN {
		doc["allow-lan"] = true
		return nil
	}
	return restrictToLoopback(doc)
}

func patchFDTUN(doc map[string]any, options RunOptions, host Host) error {
	doc["ipv6"] = true
	tun := section(doc, "tun")
	tun["enable"] = true
	tun["auto-route"] = false
	tun["auto-redirect"] = false
	tun["auto-detect-interface"] = false
	tun["strict-route"] = false
	tun["dns-mode"] = "disabled"
	tun["file-descriptor"] = 0
	delete(tun, "device")
	tun["inet6-address"] = []any{FDNetwork.Inet6.String()}
	tun["mtu"] = int(FDNetwork.MTU)
	if options.Stack != "" {
		tun["stack"] = options.Stack
	}
	switch stack, _ := tun["stack"].(string); {
	case stack == "":
		tun["stack"] = defaultFDStack()
	case host.IncludeAllNetworks && breaksAllNetworks(stack):
		if host.Warn != nil {
			host.Warn(fmt.Sprintf("the %s TUN stack does not work while the tunnel includes all networks; using %s",
				stack, defaultFDStack()))
		}
		tun["stack"] = defaultFDStack()
	}
	dns := section(doc, "dns")
	dns["enable"] = true
	dns["fake-ip-range"] = fdFakeIPRange
	setMixedPort(doc, options)
	if options.AllowLAN {
		doc["allow-lan"] = true
		return nil
	}
	return restrictToLoopback(doc)
}

func defaultFDStack() string {
	if features.WithGVisor {
		return "gvisor"
	}
	return "mips"
}

func breaksAllNetworks(stack string) bool {
	return strings.EqualFold(stack, C.TunSystem.String()) || strings.EqualFold(stack, C.TunMixed.String())
}

func setMixedPort(doc map[string]any, options RunOptions) {
	if options.MixedPort != 0 {
		doc["mixed-port"] = int(options.MixedPort)
	}
}

func dropSystemListeners(doc map[string]any) error {
	listeners, err := listenerMaps(doc)
	if err != nil {
		return err
	}
	kept := make([]any, 0, len(listeners))
	for _, listener := range listeners {
		kind, _ := listener["type"].(string)
		if !systemListenerTypes[strings.ToLower(kind)] {
			kept = append(kept, listener)
		}
	}
	if _, ok := doc["listeners"]; ok {
		doc["listeners"] = kept
	}
	return nil
}

func listenerMaps(doc map[string]any) ([]map[string]any, error) {
	raw, ok := doc["listeners"]
	if !ok || raw == nil {
		return nil, nil
	}
	items, ok := raw.([]any)
	if !ok {
		return nil, errors.New("listeners must be a list")
	}
	out := make([]map[string]any, 0, len(items))
	for i, item := range items {
		listener, ok := item.(map[string]any)
		if !ok {
			return nil, fmt.Errorf("listeners[%d] must be a mapping", i)
		}
		out = append(out, listener)
	}
	return out, nil
}

func restrictToLoopback(doc map[string]any) error {
	doc["allow-lan"] = false
	doc["bind-address"] = loopback
	listeners, err := listenerMaps(doc)
	if err != nil {
		return err
	}
	for _, listener := range listeners {
		listener["listen"] = loopback
	}
	if err := loopbackTunnels(doc); err != nil {
		return err
	}
	for _, key := range []string{"dns", "tuic-server"} {
		block, ok := doc[key].(map[string]any)
		if !ok {
			continue
		}
		if err := loopbackField(block, "listen", key+".listen"); err != nil {
			return err
		}
	}
	for _, key := range []string{"ss-config", "vmess-config"} {
		if err := loopbackURL(doc, key); err != nil {
			return err
		}
	}
	return nil
}

func loopbackTunnels(doc map[string]any) error {
	raw, ok := doc["tunnels"]
	if !ok || raw == nil {
		return nil
	}
	items, ok := raw.([]any)
	if !ok {
		return errors.New("tunnels must be a list")
	}
	for i, item := range items {
		name := fmt.Sprintf("tunnels[%d]", i)
		switch tunnel := item.(type) {
		case string:
			parts := strings.Split(tunnel, ",")
			if len(parts) < 3 {
				return fmt.Errorf("%s is not network,address,target[,proxy]", name)
			}
			address, err := withLoopbackHost(strings.TrimSpace(parts[1]))
			if err != nil {
				return fmt.Errorf("%s: %w", name, err)
			}
			parts[1] = address
			items[i] = strings.Join(parts, ",")
		case map[string]any:
			if err := loopbackField(tunnel, "address", name+".address"); err != nil {
				return err
			}
		default:
			return fmt.Errorf("%s must be a string or a mapping", name)
		}
	}
	return nil
}

func loopbackField(block map[string]any, key string, name string) error {
	raw, ok := block[key]
	if !ok || raw == nil {
		return nil
	}
	address, ok := raw.(string)
	if !ok {
		return fmt.Errorf("%s must be a string", name)
	}
	if address == "" {
		return nil
	}
	rewritten, err := withLoopbackHost(address)
	if err != nil {
		return fmt.Errorf("%s: %w", name, err)
	}
	block[key] = rewritten
	return nil
}

func loopbackURL(doc map[string]any, key string) error {
	raw, ok := doc[key]
	if !ok || raw == nil {
		return nil
	}
	value, ok := raw.(string)
	if !ok {
		return fmt.Errorf("%s must be a string", key)
	}
	if value == "" {
		return nil
	}
	parsed, err := url.Parse(value)
	if err != nil {
		return fmt.Errorf("%s: %w", key, err)
	}
	if parsed.Host, err = withLoopbackHost(parsed.Host); err != nil {
		return fmt.Errorf("%s: %w", key, err)
	}
	doc[key] = parsed.String()
	return nil
}

func withLoopbackHost(address string) (string, error) {
	_, port, err := net.SplitHostPort(address)
	if err != nil {
		return "", err
	}
	return net.JoinHostPort(loopback, port), nil
}

func applyIPVersion(doc map[string]any, version string) {
	doc["ipv6"] = true
	dns := section(doc, "dns")
	dns["ipv6"] = version != "ipv4"
	if version == "ipv4" {
		dns["fake-ip-range6"] = ""
		const reject = "IP-CIDR6,::/0,REJECT,no-resolve"
		if rules, ok := doc["rules"].([]any); ok || doc["rules"] == nil {
			if i := slices.Index(rules, any(reject)); i >= 0 {
				rules = slices.Delete(rules, i, i+1)
			}
			doc["rules"] = append([]any{reject}, rules...)
		}
	}
	setVersion := func(proxy map[string]any) {
		if _, ok := proxy["ip-version"]; !ok || version == "ipv4" {
			proxy["ip-version"] = version
		}
	}
	proxies, _ := doc["proxies"].([]any)
	for _, item := range proxies {
		if proxy, ok := item.(map[string]any); ok {
			setVersion(proxy)
		}
	}
	providers, _ := doc["proxy-providers"].(map[string]any)
	for _, item := range providers {
		if provider, ok := item.(map[string]any); ok {
			setVersion(section(provider, "override"))
		}
	}
}
