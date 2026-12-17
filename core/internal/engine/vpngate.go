package engine

import (
	"context"
	"fmt"

	"github.com/metacubex/mihomo/component/proxydialer"
	"github.com/metacubex/mihomo/tunnel"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/vpngate"
)

var vpnGateAPI = vpngate.API

func (e *Engine) ListVpnGate(ctx context.Context, via string) ([]*controlpb.VpnGateServer, error) {
	if !e.running() {
		return nil, ErrNotRunning
	}
	if _, ok := tunnel.Proxies()[via]; !ok {
		return nil, fmt.Errorf("%w: the running configuration has no group %q", ErrInvalidArgument, via)
	}
	client := vpngate.NewClient(proxydialer.NewByName(via, tunnel.Tunnel).DialContext)
	defer client.CloseIdleConnections()
	return vpngate.List(ctx, client, vpnGateAPI)
}
