package engine

import (
	"fmt"
	"net/netip"
	"slices"

	geo "github.com/metacubex/mihomo/component/geodata"
	"github.com/metacubex/mihomo/config"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/log"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/controlpb"
)

type admittedConfig struct {
	cfg       *config.Config
	files     geoFiles
	geoBefore geo.UsageCounters
	prepared  *admission.Prepared
	doc       map[string]any
	networks  []string
	report    *controlpb.CompositionReport
	entries   *ruleEntries
	ipStack   int
}

func (e *Engine) admit(profile admission.Profile) (*admittedConfig, error) {
	homeInUse = e.home
	return admitProfile(profile, admission.Host{
		Tun: e.tunMode, IncludeAllNetworks: e.includeAllNetworks, Template: e.template.Client(), Pins: e.pins,
	})
}

func admitProfile(profile admission.Profile, host admission.Host) (*admittedConfig, error) {
	host.Warn = func(message string) { log.Warnln("[engine] %s", message) }
	prepared, err := admission.Prepare(profile, host)
	if err != nil {
		return nil, err
	}
	return parsePrepared(prepared)
}

func parsePrepared(prepared *admission.Prepared) (*admittedConfig, error) {
	raw, err := config.UnmarshalRawConfig(prepared.YAML)
	if err != nil {
		return nil, invalidConfig(err)
	}
	files := make(geoFiles)
	files.deferGeo(raw)
	before := geo.Usage()
	cfg, err := config.ParseRawConfig(raw)
	if err != nil && files.markInvalid() {
		raw, err = config.UnmarshalRawConfig(prepared.YAML)
		if err != nil {
			return nil, invalidConfig(err)
		}
		files.deferGeo(raw)
		cfg, err = config.ParseRawConfig(raw)
	}
	if err != nil {
		return nil, invalidConfig(err)
	}
	if cfg.General.Tun.Enable {
		tun := &cfg.General.Tun
		tun.Inet6Address = []netip.Prefix{admission.FDNetwork.Inet6}
		ipv6 := func(p netip.Prefix) bool { return p.Addr().Is6() }
		tun.RouteAddress = slices.DeleteFunc(tun.RouteAddress, ipv6)
		tun.RouteExcludeAddress = slices.DeleteFunc(tun.RouteExcludeAddress, ipv6)
		tun.Inet4RouteExcludeAddress = slices.DeleteFunc(tun.Inet4RouteExcludeAddress, ipv6)
	}
	if prepared.IPVersion != C.DualStack {
		configureIPStack(cfg, prepared.IPVersion)
	}
	if err := admission.Verify(cfg, prepared); err != nil {
		return nil, err
	}
	admitted := &admittedConfig{cfg: cfg, files: files, geoBefore: before, prepared: prepared, doc: prepared.Document, networks: prepared.Networks,
		ipStack: ipStackRules(prepared.IPVersion)}
	if composed := prepared.Composed; composed != nil {
		admitted.report = composed.Report
		lines := raw.Rule
		if prepared.IPVersion == C.IPv4Prefer || prepared.IPVersion == C.IPv6Prefer {
			lines = append([]string{""}, lines...)
		}
		admitted.entries = newRuleEntries(composed, lines, cfg)
	}
	return admitted, nil
}

func invalidConfig(err error) error {
	return fmt.Errorf("%w: %w", ErrInvalidConfig, err)
}
