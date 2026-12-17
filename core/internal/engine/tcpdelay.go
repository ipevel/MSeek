package engine

import (
	"context"
	"net"
	"sync"
	"time"

	"github.com/metacubex/mihomo/component/dialer"
	"github.com/metacubex/mihomo/component/resolver"
	C "github.com/metacubex/mihomo/constant"
)

const (
	tcpTestConcurrency = 32
	maxGroupNesting    = 8
)

var tcpTypes = map[C.AdapterType]bool{
	C.Shadowsocks:  true,
	C.ShadowsocksR: true,
	C.Snell:        true,
	C.Socks5:       true,
	C.Http:         true,
	C.Vmess:        true,
	C.Vless:        true,
	C.Trojan:       true,
	C.Ssh:          true,
	C.AnyTLS:       true,
	C.Sudoku:       true,
}

type tcpResult struct {
	addr  string
	delay uint32
}

func tcpNode(proxy C.Proxy) (C.Proxy, bool) {
	for range maxGroupNesting {
		group, ok := groupOf(proxy)
		if !ok {
			return proxy, tcpTypes[proxy.Type()] && proxy.Addr() != "" && proxy.ProxyInfo().DialerProxy == ""
		}
		now := group.Now()
		proxy = nil
		for _, member := range group.Proxies() {
			if member.Name() == now {
				proxy = member
				break
			}
		}
		if proxy == nil {
			return nil, false
		}
	}
	return nil, false
}

func (e *Engine) clearTCPDelays() {
	e.tcpMu.Lock()
	e.tcpDelays = nil
	e.tcpMu.Unlock()
}

func (e *Engine) recordTCPDelay(node C.Proxy, delay uint32) {
	e.tcpMu.Lock()
	defer e.tcpMu.Unlock()
	if e.tcpDelays == nil {
		e.tcpDelays = map[string]tcpResult{}
	}
	e.tcpDelays[node.Name()] = tcpResult{addr: node.Addr(), delay: delay}
}

func (e *Engine) tcpDelay(proxy C.Proxy) (uint32, bool) {
	node, ok := tcpNode(proxy)
	if !ok {
		return 0, false
	}
	e.tcpMu.Lock()
	result, ok := e.tcpDelays[node.Name()]
	e.tcpMu.Unlock()
	if !ok || result.addr != node.Addr() {
		return 0, false
	}
	return result.delay, true
}

func (e *Engine) testTCP(ctx context.Context, groups []C.Proxy) {
	seen := map[string]bool{}
	var nodes []C.Proxy
	for _, proxy := range groups {
		group, _ := groupOf(proxy)
		for _, member := range group.Proxies() {
			if node, ok := tcpNode(member); ok && !seen[node.Name()] {
				seen[node.Name()] = true
				nodes = append(nodes, node)
			}
		}
	}
	slots := make(chan struct{}, tcpTestConcurrency)
	var wg sync.WaitGroup
	for _, node := range nodes {
		select {
		case slots <- struct{}{}:
		case <-ctx.Done():
		}
		if ctx.Err() != nil {
			break
		}
		wg.Go(func() {
			defer func() { <-slots }()
			e.recordTCPDelay(node, dialTCP(ctx, node))
		})
	}
	wg.Wait()
}

func dialTCP(ctx context.Context, node C.Proxy) uint32 {
	addr := node.Addr()
	host, _, err := net.SplitHostPort(addr)
	if err != nil {
		return 0
	}
	if _, err := resolver.LookupIPWithResolver(ctx, host, resolver.ProxyServerHostResolver.Load()); err != nil {
		return 0
	}
	info := node.ProxyInfo()
	var options []dialer.Option
	if info.Interface != "" {
		options = append(options, dialer.WithInterface(info.Interface))
	}
	if info.RoutingMark != 0 {
		options = append(options, dialer.WithRoutingMark(info.RoutingMark))
	}
	start := time.Now()
	conn, err := dialer.DialContext(ctx, "tcp", addr, options...)
	if err != nil {
		return 0
	}
	elapsed := time.Since(start)
	_ = conn.Close()
	return uint32(max(elapsed.Milliseconds(), 1))
}
