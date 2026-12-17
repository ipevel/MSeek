package engine

import (
	"context"
	"fmt"

	"github.com/metacubex/mihomo/component/proxydialer"
	"github.com/metacubex/mihomo/tunnel"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/warp"
)

var warpAPI = warp.API

func (e *Engine) RegisterWarp(ctx context.Context, via string, request warp.Request) (*controlpb.WarpAccount, error) {
	if !e.running() {
		return nil, ErrNotRunning
	}
	if _, ok := tunnel.Proxies()[via]; !ok {
		return nil, fmt.Errorf("%w: the running configuration has no group %q", ErrInvalidArgument, via)
	}
	client := warp.NewClient(proxydialer.NewByName(via, tunnel.Tunnel).DialContext)
	defer client.CloseIdleConnections()
	return warp.Register(ctx, client, warpAPI, request)
}
