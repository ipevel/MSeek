//go:build linux && tuntest

package engine

import (
	"net"
	"net/netip"
	"os"
	"slices"
	"syscall"
	"testing"
	"time"

	"github.com/metacubex/mihomo/common/yaml"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/listener"
	"golang.org/x/sys/unix"

	"github.com/ipevel/MSeek/core/internal/admission"
)

func udpTarget(t *testing.T) netip.AddrPort {
	t.Helper()
	value := os.Getenv("MSEEK_TUN_UDP_TARGET")
	if value == "" {
		t.Fatal("MSEEK_TUN_UDP_TARGET names the UDP echo server outside the namespace")
	}
	target, err := netip.ParseAddrPort(value)
	if err != nil {
		t.Fatalf("MSEEK_TUN_UDP_TARGET: %v", err)
	}
	return target
}

func tunUDPSizes() []int {
	conf := listener.GetTunConf()
	mtu := conf.MTU
	if mtu == 0 {
		mtu = 9000
	}
	whole := int(mtu) - 20 - 8
	if conf.Stack == C.TunSystem {
		return []int{1, 1200, 1472, 4000, whole}
	}
	return []int{1, 1200, 1472, 4000, whole, whole + 1000}
}

func udpThroughTUN(t *testing.T, engine *Engine, target netip.AddrPort) {
	t.Helper()
	conn, err := net.DialUDP("udp4", nil, net.UDPAddrFromAddrPort(target))
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	before := engine.Traffic()
	buffer := make([]byte, 65535)
	send := func(payload []byte) error {
		_, err := conn.Write(payload)
		return err
	}
	receive := func(deadline time.Time) ([]byte, error) {
		_ = conn.SetReadDeadline(deadline)
		n, err := conn.Read(buffer)
		return buffer[:n], err
	}
	for i, size := range tunUDPSizes() {
		if err := echoed(uint64(i+1), size, 3, send, receive); err != nil {
			t.Errorf("UDP to %s through the TUN: %v", target, err)
		}
	}
	for deadline := time.Now().Add(5 * time.Second); ; {
		after := engine.Traffic()
		if after.GetDownTotalBytes() > before.GetDownTotalBytes() && after.GetUpTotalBytes() > before.GetUpTotalBytes() {
			return
		}
		if time.Now().After(deadline) {
			t.Fatalf("mihomo carried no UDP: %v -> %v", before, after)
		}
		time.Sleep(20 * time.Millisecond)
	}
}

func bindToDevice(name string) func(network, address string, c syscall.RawConn) error {
	return func(_, _ string, c syscall.RawConn) error {
		var err error
		if controlErr := c.Control(func(fd uintptr) { err = unix.BindToDevice(int(fd), name) }); controlErr != nil {
			return controlErr
		}
		return err
	}
}

func udpThroughTUNNode(t *testing.T, engine *Engine, target netip.AddrPort, outbound string, profile admission.Profile) {
	t.Helper()
	tunnel := &nodeTunnel{remote: netip.PrefixFrom(target.Addr(), 32), control: bindToDevice(outbound)}
	node := startNode(t, shadowsocksNode(), tunnel)
	node["interface-name"] = "lo"
	override, err := yaml.Marshal(map[string]any{
		"proxies":      []any{node},
		"proxy-groups": []any{map[string]any{"name": "PROXY", "type": "select", "proxies": []any{"node"}}},
		"rules":        []any{"MATCH,PROXY"},
	})
	if err != nil {
		t.Fatal(err)
	}
	profile.Overrides = append(slices.Clone(profile.Overrides), override)
	if _, err := engine.Reload(profile); err != nil {
		t.Fatalf("Reload onto the node: %v", err)
	}
	udpThroughTUN(t, engine, target)
	if tunnel.datagram.Load() == 0 {
		t.Fatal("the datagrams went around the node")
	}
}
