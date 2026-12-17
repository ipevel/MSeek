package admission

import "net/netip"

type TunnelNetwork struct {
	Inet4 netip.Prefix
	Inet6 netip.Prefix
	MTU   uint32
}

func (n TunnelNetwork) DNSServer() netip.Addr {
	return n.Inet4.Addr().Next()
}

const fdFakeIPRange = "198.18.0.1/16"

var FDNetwork = TunnelNetwork{
	Inet4: netip.PrefixFrom(netip.MustParsePrefix(fdFakeIPRange).Addr(), 30),
	Inet6: netip.MustParsePrefix("fdfe:dcba:9876::1/126"),
	MTU:   9000,
}
