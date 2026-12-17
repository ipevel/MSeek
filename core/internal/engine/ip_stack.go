package engine

import (
	"context"
	"net"
	"net/netip"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"

	"github.com/metacubex/mihomo/adapter"
	"github.com/metacubex/mihomo/adapter/outbound"
	"github.com/metacubex/mihomo/component/dialer"
	"github.com/metacubex/mihomo/component/resolver"
	"github.com/metacubex/mihomo/component/trie"
	"github.com/metacubex/mihomo/config"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/rules/common"

	"github.com/ipevel/MSeek/core/internal/admission"
)

type ipv6Rule struct {
	C.Rule
	reachable func(netip.Addr) bool
}

func (r *ipv6Rule) Match(m *C.Metadata, helper C.RuleMatchHelper) (bool, string) {
	match, target := r.Rule.Match(m, helper)
	return match && !r.reachable(m.DstIP), target
}

func hasIPv6Route(dst netip.Addr) bool {
	conn, err := dialer.DialContext(context.Background(), "udp6", netip.AddrPortFrom(dst, 443).String())
	if err != nil {
		return false
	}
	defer conn.Close()
	local := conn.LocalAddr().(*net.UDPAddr).AddrPort().Addr()
	return !admission.FDNetwork.Inet6.Contains(local)
}

type guardedProxy struct {
	C.Proxy
	rule   C.Rule
	reject C.Proxy
}

func (p *guardedProxy) target(m *C.Metadata) C.Proxy {
	if reject, _ := p.rule.Match(m, C.RuleMatchHelper{}); reject {
		return p.reject
	}
	return p.Proxy
}

func (p *guardedProxy) DialContext(ctx context.Context, m *C.Metadata) (C.Conn, error) {
	return p.target(m).DialContext(ctx, m)
}

func (p *guardedProxy) ListenPacketContext(ctx context.Context, m *C.Metadata) (C.PacketConn, error) {
	return p.target(m).ListenPacketContext(ctx, m)
}

func ipStackRules(version C.DNSPrefer) int {
	if version == C.DualStack {
		return 0
	}
	return 1
}

func configureIPStack(cfg *config.Config, version C.DNSPrefer) {
	direct := cfg.Proxies["DIRECT"].(*adapter.Proxy)
	direct.ProxyAdapter = outbound.NewDirectWithOption(outbound.DirectOption{
		Name:        "DIRECT",
		BasicOption: outbound.BasicOption{IPVersion: version},
	})
	if version == C.IPv4Only {
		hosts := trie.New[resolver.HostValue]()
		cfg.Hosts.Foreach(func(domain string, value resolver.HostValue) bool {
			value.IPs = slices.DeleteFunc(value.IPs, netip.Addr.Is6)
			if value.IsDomain || len(value.IPs) > 0 {
				_ = hosts.Insert(domain, value)
			}
			return true
		})
		pinDualStackHosts(cfg.Hosts, hosts)
		hosts.Optimize()
		cfg.Hosts = hosts
	} else {
		cidr, _ := common.NewIPCIDR("::/0", "REJECT", common.WithIPCIDRNoResolve(true))
		cfg.Rules = append([]C.Rule{&ipv6Rule{cidr, hasIPv6Route}}, cfg.Rules...)
	}
	for _, name := range []string{"DIRECT", "GLOBAL"} {
		cfg.Proxies[name] = &guardedProxy{cfg.Proxies[name], cfg.Rules[0], cfg.Proxies["REJECT"]}
	}
}

var hostsPath = func() string {
	if runtime.GOOS == "windows" {
		return filepath.Join(os.Getenv("SystemRoot"), "System32", "drivers", "etc", "hosts")
	}
	return "/etc/hosts"
}()

func pinDualStackHosts(configured, hosts *trie.DomainTrie[resolver.HostValue]) {
	data, err := os.ReadFile(hostsPath)
	if err != nil {
		return
	}
	ipv4 := make(map[string][]netip.Addr)
	ipv6 := make(map[string]bool)
	for line := range strings.SplitSeq(string(data), "\n") {
		entry, _, _ := strings.Cut(line, "#")
		fields := strings.Fields(entry)
		if len(fields) < 2 {
			continue
		}
		ip, err := netip.ParseAddr(fields[0])
		if err != nil {
			continue
		}
		for _, alias := range fields[1:] {
			name := strings.ToLower(alias)
			if ip.Is4() {
				ipv4[name] = append(ipv4[name], ip)
			} else {
				ipv6[name] = true
			}
		}
	}
	for name, ips := range ipv4 {
		if ipv6[name] && configured.Search(name) == nil {
			_ = hosts.Insert(name, resolver.HostValue{IPs: ips})
		}
	}
}
