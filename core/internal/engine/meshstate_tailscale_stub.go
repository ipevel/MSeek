//go:build !with_gvisor || no_tailscale

package engine

import (
	"context"

	"github.com/metacubex/mihomo/adapter/outbound"

	"github.com/ipevel/MSeek/core/internal/controlpb"
)

func tailscaleStatus(context.Context, *outbound.Tailscale, *controlpb.MeshStatus) error {
	return errNoTailscale
}

func tailscaleLogin(context.Context, *outbound.Tailscale) (string, error) {
	return "", errNoTailscale
}
