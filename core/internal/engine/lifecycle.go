package engine

import (
	"fmt"
	"io"
	"net"
	"strconv"
	"strings"

	"github.com/metacubex/mihomo/config"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/hub"
	"github.com/metacubex/mihomo/hub/executor"
	"github.com/metacubex/mihomo/listener"
	"github.com/metacubex/mihomo/log"
	"github.com/metacubex/mihomo/tunnel"
	"github.com/metacubex/mihomo/tunnel/statistic"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/controlpb"
)

func (e *Engine) Validate(profile admission.Profile) (*controlpb.CompositionReport, error) {
	e.lifecycle.Lock()
	defer e.lifecycle.Unlock()
	if err := e.checkOpen(); err != nil {
		return nil, err
	}
	admitted, err := e.admit(profile)
	if err != nil {
		return nil, err
	}
	return admitted.report, nil
}

func (e *Engine) apply(admitted *admittedConfig) {
	e.stopGeo()
	e.applyRuntime(admitted)
	e.startGeo(admitted)
}

func (e *Engine) applyRuntime(admitted *admittedConfig) {
	mesh := e.adoptMesh(admitted)
	closeReplaced(mesh)
	runtimeConfig := *admitted.cfg
	if admitted.prepared.IPVersion == C.IPv4Only {
		general := *runtimeConfig.General
		general.IPv6 = false
		runtimeConfig.General = &general
	}
	hub.ApplyConfig(&runtimeConfig)
	e.settleTUN()
	e.setEntries(admitted.entries, admitted.ipStack)
	e.clearTCPDelays()
	e.groupURLs.Clear()
	e.runMesh(mesh)
}

func (e *Engine) prepareTUN(cfg *config.Config) error {
	if e.tun == nil {
		return nil
	}
	return e.tun.prepare(&cfg.General.Tun, listener.LastTunConf)
}

func (e *Engine) settleTUN() {
	if e.tun != nil {
		e.tun.settle(listener.LastTunConf)
	}
	enabled := listener.GetTunConf().Enable
	e.mu.Lock()
	e.tunEnabled = enabled
	e.mu.Unlock()
}

func (e *Engine) Start(profile admission.Profile) (*controlpb.CompositionReport, error) {
	e.lifecycle.Lock()
	defer e.lifecycle.Unlock()
	if err := e.checkOpen(); err != nil {
		return nil, err
	}
	if state := e.State(); state == controlpb.RunState_RUN_STATE_RUNNING {
		return nil, ErrAlreadyRunning
	}
	admitted, err := e.admit(profile)
	if err != nil {
		return nil, err
	}
	cfg := admitted.cfg
	if err := probePorts(cfg); err != nil {
		e.setState(controlpb.RunState_RUN_STATE_FAILED, err)
		return nil, fmt.Errorf("%w: %w", ErrApplyFailed, err)
	}
	if err := e.prepareTUN(cfg); err != nil {
		e.setState(controlpb.RunState_RUN_STATE_FAILED, err)
		return nil, fmt.Errorf("%w: %w", ErrApplyFailed, err)
	}
	e.setState(controlpb.RunState_RUN_STATE_STARTING, nil)
	e.apply(admitted)
	if err := checkApplied(cfg); err != nil {
		e.teardown()
		e.setState(controlpb.RunState_RUN_STATE_FAILED, err)
		return nil, fmt.Errorf("%w: %w", ErrApplyFailed, err)
	}
	e.setState(controlpb.RunState_RUN_STATE_RUNNING, nil)
	return admitted.report, nil
}

func (e *Engine) Reload(profile admission.Profile) (*controlpb.CompositionReport, error) {
	e.lifecycle.Lock()
	defer e.lifecycle.Unlock()
	if err := e.checkOpen(); err != nil {
		return nil, err
	}
	if !e.running() {
		return nil, ErrNotRunning
	}
	admitted, err := e.admit(profile)
	if err != nil {
		return nil, err
	}
	cfg := admitted.cfg
	if err := probePorts(cfg); err != nil {
		return nil, fmt.Errorf("%w: %w", ErrApplyFailed, err)
	}
	if err := e.prepareTUN(cfg); err != nil {
		return nil, fmt.Errorf("%w: %w", ErrApplyFailed, err)
	}
	e.apply(admitted)
	if err := checkApplied(cfg); err != nil {
		e.mu.Lock()
		e.lastError = err
		e.mu.Unlock()
		return nil, fmt.Errorf("%w: %w", ErrApplyFailed, err)
	}
	e.mu.Lock()
	e.lastError = nil
	e.mu.Unlock()
	return admitted.report, nil
}

func (e *Engine) Stop() error {
	e.lifecycle.Lock()
	defer e.lifecycle.Unlock()
	if err := e.checkOpen(); err != nil {
		return err
	}
	switch e.State() {
	case controlpb.RunState_RUN_STATE_STOPPED:
		return nil
	case controlpb.RunState_RUN_STATE_RUNNING:
		e.setState(controlpb.RunState_RUN_STATE_STOPPING, nil)
		e.teardown()
	}
	e.setState(controlpb.RunState_RUN_STATE_STOPPED, nil)
	return nil
}

type inboundPort struct {
	name       string
	want, have int
	udp        bool
}

type InboundError struct {
	Missing []string
	Err     error
}

func (e *InboundError) Error() string {
	if e.Err != nil {
		return e.Err.Error()
	}
	return fmt.Sprintf("could not open %s; the mihomo log has the cause", strings.Join(e.Missing, ", "))
}

func (e *InboundError) Unwrap() error { return e.Err }

func (p inboundPort) unopened(err error) error {
	return &InboundError{Missing: []string{fmt.Sprintf("%s %d", p.name, p.want)}, Err: err}
}

func inboundPorts(cfg *config.Config) []inboundPort {
	general := cfg.General
	ports := listener.GetPorts()
	return []inboundPort{
		{"port", general.Port, ports.Port, false},
		{"socks-port", general.SocksPort, ports.SocksPort, true},
		{"mixed-port", general.MixedPort, ports.MixedPort, true},
		{"redir-port", general.RedirPort, ports.RedirPort, false},
		{"tproxy-port", general.TProxyPort, ports.TProxyPort, false},
	}
}

func probePorts(cfg *config.Config) error {
	general := cfg.General
	ports := inboundPorts(cfg)
	open := make(map[int]bool, len(ports))
	for _, port := range ports {
		open[port.have] = true
	}
	for _, port := range ports {
		if port.want == 0 || open[port.want] {
			continue
		}
		address := inboundAddress(general.BindAddress, port.want, general.AllowLan)
		tcp, err := net.Listen("tcp", address)
		if err != nil {
			return port.unopened(err)
		}
		tcp.Close()
		if port.udp {
			udp, err := net.ListenPacket("udp", address)
			if err != nil {
				return port.unopened(err)
			}
			udp.Close()
		}
	}
	return nil
}

func inboundAddress(bindAddress string, port int, allowLAN bool) string {
	switch {
	case !allowLAN:
		bindAddress = "127.0.0.1"
	case bindAddress == "*":
		bindAddress = ""
	}
	return net.JoinHostPort(bindAddress, strconv.Itoa(port))
}

func checkApplied(cfg *config.Config) error {
	general := cfg.General
	var missing []string
	for _, port := range inboundPorts(cfg) {
		if port.want != 0 && port.want != port.have {
			missing = append(missing, fmt.Sprintf("%s %d", port.name, port.want))
		}
	}
	if general.Tun.Enable && !listener.GetTunConf().Enable {
		missing = append(missing, "TUN")
	}
	if len(missing) != 0 {
		return &InboundError{Missing: missing}
	}
	return nil
}

func idleConfig() (*config.Config, error) {
	source := fmt.Sprintf("mode: %s\nlog-level: %s\nrules: [MATCH,DIRECT]\n", tunnel.Mode(), log.Level())
	admitted, err := admitProfile(admission.Profile{Config: []byte(source)}, admission.Host{Tun: admission.TunNone})
	if err != nil {
		return nil, err
	}
	return admitted.cfg, nil
}

func (e *Engine) teardown() {
	e.stopGeo()
	e.setEntries(nil, 0)
	e.clearTCPDelays()
	e.groupURLs.Clear()
	proxies := tunnel.Proxies()
	providers := tunnel.Providers()
	ruleProviders := tunnel.RuleProviders()
	executor.Shutdown()
	closeInbounds()
	if idle, err := idleConfig(); err != nil {
		log.Errorln("[engine] idle configuration: %s", err)
	} else {
		hub.ApplyConfig(idle)
	}
	e.closeMesh()
	e.settleTUN()
	statistic.DefaultManager.Range(func(c statistic.Tracker) bool {
		_ = c.Close()
		return true
	})
	for _, proxy := range proxies {
		_ = proxy.Close()
	}
	for _, provider := range providers {
		for _, proxy := range provider.Proxies() {
			_ = proxy.Close()
		}
		closeProvider(provider)
	}
	for _, provider := range ruleProviders {
		closeProvider(provider)
	}
}

func closeInbounds() {
	listener.PatchInboundListeners(nil, tunnel.Tunnel, true)
	listener.ReCreateHTTP(0, tunnel.Tunnel)
	listener.ReCreateSocks(0, tunnel.Tunnel)
	listener.ReCreateMixed(0, tunnel.Tunnel)
}

func closeProvider(provider any) {
	if closer, ok := provider.(io.Closer); ok {
		_ = closer.Close()
	}
}
