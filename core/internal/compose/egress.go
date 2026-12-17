package compose

import (
	"cmp"
	"errors"
	"fmt"
	"strings"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/warp"
)

var warpDNS = []any{"1.1.1.1", "2606:4700:4700::1111"}

func warpName(locale string) string {
	if locale == localeEN {
		return "WARP exit"
	}
	return "WARP 出口"
}

func (c *composer) warpOutbound(report *controlpb.CompositionReport) (map[string]any, error) {
	account := c.warp
	server, port, err := warp.SplitEndpoint(account.GetEndpoint())
	if err != nil {
		return nil, err
	}
	switch {
	case account.GetPrivateKey() == "" || account.GetPeerPublicKey() == "":
		return nil, errors.New("the device has no keys")
	case account.GetAddressV4() == "" && account.GetAddressV6() == "":
		return nil, errors.New("the device has no addresses")
	}
	outbound := map[string]any{
		"name":               warpName(c.plan.Locale),
		"type":               "masque",
		"server":             server,
		"port":               port,
		"private-key":        account.GetPrivateKey(),
		"public-key":         account.GetPeerPublicKey(),
		"mtu":                1280,
		"udp":                true,
		"remote-dns-resolve": true,
		"dns":                warpDNS,
		"dialer-proxy":       c.via(EgressWarp, c.plan.Egress.Warp.Via, report),
	}
	if v4 := account.GetAddressV4(); v4 != "" {
		outbound["ip"] = v4
	}
	if v6 := account.GetAddressV6(); v6 != "" {
		outbound["ipv6"] = v6
	}
	switch account.GetProtocol() {
	case controlpb.WarpProtocol_WARP_PROTOCOL_UNSPECIFIED, controlpb.WarpProtocol_WARP_PROTOCOL_MASQUE_H2:
		outbound["network"] = "h2"
	case controlpb.WarpProtocol_WARP_PROTOCOL_MASQUE_H3:
	case controlpb.WarpProtocol_WARP_PROTOCOL_WIREGUARD:
		outbound["type"] = "wireguard"
		if clientID := account.GetClientId(); clientID != "" {
			reserved, err := warp.Reserved(clientID)
			if err != nil {
				return nil, err
			}
			outbound["reserved"] = []any{reserved[0], reserved[1], reserved[2]}
		}
	default:
		return nil, errors.New("unknown protocol " + account.GetProtocol().String())
	}
	return outbound, nil
}

func (c *composer) via(exit, id string, report *controlpb.CompositionReport) string {
	if id == "" {
		id = GroupProxy
	}
	if g, ok := c.byID[id]; ok && !g.empty() {
		return g.name
	}
	report.Warnings = append(report.Warnings, &controlpb.CompositionWarning{
		EntryId: exit,
		Reason:  ReasonViaEmpty,
		Target:  id,
	})
	return c.byID[GroupProxy].name
}

var vpnGateDNS = []any{"1.1.1.1", "8.8.8.8"}

const (
	vpnGateInterval         = 120
	vpnGateTimeout          = 5000
	vpnGateMaxFailedTimes   = 2
	vpnGateHandshakeTimeout = 15
	vpnGatePing             = 10
	vpnGatePingRestart      = 60
)

func vpnGateName(locale string) string {
	if locale == localeEN {
		return "VPN Gate exit"
	}
	return "VPN Gate 出口"
}

func vpnGateServerName(server *controlpb.VpnGateServer) string {
	return "VPN Gate " + server.GetCountry() + " " + server.GetHostName()
}

func checkVpnGate(servers []*controlpb.VpnGateServer) error {
	seen := map[string]bool{}
	for _, server := range servers {
		host := server.GetHostName()
		switch {
		case host == "" || strings.ContainsAny(host, ", \r\n") || strings.ContainsAny(server.GetCountry(), ", \r\n"):
			return fmt.Errorf("server %q has no usable name", host)
		case seen[host]:
			return fmt.Errorf("server %q appears twice", host)
		case server.GetOpenvpn() == nil:
			return fmt.Errorf("server %q has no OpenVPN options", host)
		}
		seen[host] = true
	}
	return nil
}

func (c *composer) vpnGateExit(report *controlpb.CompositionReport) ([]any, map[string]any) {
	settings := c.plan.Egress.VpnGate
	via := c.via(EgressVpnGate, settings.Via, report)
	outbounds := make([]any, 0, len(c.vpnGate))
	names := make([]any, 0, len(c.vpnGate))
	for _, server := range c.vpnGate {
		options := server.GetOpenvpn()
		outbound := map[string]any{
			"name":               vpnGateServerName(server),
			"type":               "openvpn",
			"server":             options.GetServer(),
			"port":               int(options.GetPort()),
			"proto":              cmp.Or(options.GetProto(), "tcp"),
			"cipher":             options.GetCipher(),
			"auth":               options.GetAuth(),
			"ca":                 options.GetCa(),
			"handshake-timeout":  vpnGateHandshakeTimeout,
			"ping":               vpnGatePing,
			"ping-restart":       vpnGatePingRestart,
			"udp":                true,
			"remote-dns-resolve": true,
			"dns":                vpnGateDNS,
			"dialer-proxy":       via,
		}
		if ciphers := options.GetDataCiphers(); len(ciphers) != 0 {
			list := make([]any, len(ciphers))
			for i, cipher := range ciphers {
				list[i] = cipher
			}
			outbound["data-ciphers"] = list
		}
		for key, value := range map[string]string{
			"comp-lzo":      options.GetCompLzo(),
			"cert":          options.GetCert(),
			"key":           options.GetKey(),
			"tls-auth":      options.GetTlsAuth(),
			"key-direction": options.GetKeyDirection(),
		} {
			if value != "" {
				outbound[key] = value
			}
		}
		outbounds = append(outbounds, outbound)
		names = append(names, outbound["name"])
	}
	group := map[string]any{
		"name":             vpnGateName(c.plan.Locale),
		"type":             "load-balance",
		"strategy":         "consistent-hashing",
		"proxies":          names,
		"interval":         vpnGateInterval,
		"timeout":          vpnGateTimeout,
		"max-failed-times": vpnGateMaxFailedTimes,
		"lazy":             true,
	}
	if settings.Mode == VpnGateSingle {
		group["type"] = "fallback"
		delete(group, "strategy")
	}
	if c.plan.TestURL != "" {
		group["url"] = c.plan.TestURL
	}
	return outbounds, group
}
