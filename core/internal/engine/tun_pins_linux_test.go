//go:build linux && tuntest

package engine

import (
	"fmt"
	"net"
	"net/url"
	"os"
	"os/exec"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/product"
	"github.com/ipevel/MSeek/core/internal/tunclean"
)

func TestPinnedTUN(t *testing.T) {
	requireTUNTestAsRoot(t)
	target := os.Getenv("MSEEK_TUN_TARGET")
	outbound := os.Getenv("MSEEK_TUN_OUTBOUND")
	if target == "" || outbound == "" {
		t.Fatal("MSEEK_TUN_TARGET names the HTTP server outside the namespace, MSEEK_TUN_OUTBOUND the link to it")
	}
	pins := productPins()
	engine, err := New(Options{HomeDir: testHome, Tun: admission.TunOwned, Pins: pins})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { engine.Close() })

	baseline := networkState(t)
	before := policyRules(t)
	profile := admission.Profile{
		Config: []byte(fmt.Sprintf(`mode: rule
log-level: debug
proxies: []
rules: ['MATCH,DIRECT']
redir-port: 7892
tun:
  stack: %s
  device: mdmoved0
  dns-mode: disabled
  iproute2-table-index: 2022
  iproute2-rule-index: 9000
  include-uid: [0]
  include-interface: [lo]
`, firstStack())),
		Overrides: [][]byte{[]byte(fmt.Sprintf(
			"tun: {device: mdmoved1, iproute2-rule-index: 9100, exclude-uid: [0], exclude-interface: [%s]}\ntproxy-port: 7893\n", outbound))},
		Options: admission.RunOptions{TUN: true},
	}
	if _, err := engine.Start(profile); err != nil {
		t.Fatalf("Start with the TUN: %v", err)
	}
	defer engine.Stop()
	waitForDevice(t, pins.Device, true)
	for _, moved := range []string{"mdmoved0", "mdmoved1"} {
		if _, err := net.InterfaceByName(moved); err == nil {
			t.Fatalf("the profile's device %s came up", moved)
		}
	}

	during := policyRules(t)
	for family, rules := range during {
		var outside, wrote []string
		for _, rule := range rules {
			if pins.HoldsRule(rulePriority(t, rule)) {
				wrote = append(wrote, rule)
			} else {
				outside = append(outside, rule)
			}
		}
		var outsideBefore []string
		for _, rule := range before[family] {
			if !pins.HoldsRule(rulePriority(t, rule)) {
				outsideBefore = append(outsideBefore, rule)
			}
		}
		if !slices.Equal(outside, outsideBefore) {
			t.Errorf("ip %s rule outside %d-%d:\n%s\nwant:\n%s", family, pins.RuleIndex, pins.RuleIndex+tunclean.RuleSpan,
				strings.Join(outside, "\n"), strings.Join(outsideBefore, "\n"))
		}
		for _, rule := range wrote {
			if strings.Contains(rule, "uidrange") || strings.Contains(rule, "iif "+outbound) ||
				strings.Contains(rule, "lookup 2022") {
				t.Errorf("ip %s rule: %s", family, rule)
			}
		}
		if family == "-4" && !slices.ContainsFunc(wrote, func(rule string) bool {
			return strings.Contains(rule, fmt.Sprintf("lookup %d", pins.Table))
		}) {
			t.Errorf("no IPv4 rule looks up table %d:\n%s", pins.Table, strings.Join(wrote, "\n"))
		}
	}
	if routes := tableRoutes(t, "-4", pins.Table); !strings.Contains(routes, "dev "+pins.Device) {
		t.Errorf("table %d:\n%s", pins.Table, routes)
	}
	for _, family := range []string{"-4", "-6"} {
		if routes := tableRoutes(t, family, 2022); routes != "" {
			t.Errorf("ip %s route show table 2022:\n%s", family, routes)
		}
	}
	for _, port := range []int{7892, 7893} {
		if listening(port) {
			t.Errorf("port %d is open; redir-port and tproxy-port are 0 under pins", port)
		}
	}
	throughTUN(t, engine, target)

	if err := engine.Stop(); err != nil {
		t.Fatal(err)
	}
	waitForDevice(t, pins.Device, false)
	if state := networkState(t); state != baseline {
		t.Fatalf("routes after Stop:\n%s\nwant:\n%s", state, baseline)
	}
	if err := tunclean.Clean(pins); err != nil {
		t.Fatalf("Clean after Stop: %v", err)
	}
	if state := networkState(t); state != baseline {
		t.Fatalf("routes after Clean:\n%s\nwant:\n%s", state, baseline)
	}
}

func requireTUNTestAsRoot(t *testing.T) {
	t.Helper()
	if os.Getenv("MSEEK_TUN_TEST") != "1" {
		t.Skip("set MSEEK_TUN_TEST=1 and run inside a network namespace")
	}
	if os.Geteuid() != 0 {
		t.Skip("creating a TUN and its rules needs root")
	}
	requireIsolatedNamespace(t)
}

func productPins() tunclean.Pins {
	return tunclean.Pins{Device: product.LinuxTunDevice, Table: product.LinuxRouteTable, RuleIndex: product.LinuxRuleIndex}
}

func firstStack() string {
	stack, _, _ := strings.Cut(os.Getenv("MSEEK_TUN_STACKS"), ",")
	if stack == "" {
		return "system"
	}
	return stack
}

func ip(t *testing.T, args ...string) string {
	t.Helper()
	output, err := exec.Command("ip", args...).CombinedOutput()
	if err != nil {
		t.Fatalf("ip %s: %v\n%s", strings.Join(args, " "), err, output)
	}
	return string(output)
}

func tableRoutes(t *testing.T, family string, table int) string {
	t.Helper()
	args := []string{family, "route", "show", "table", strconv.Itoa(table)}
	output, err := exec.Command("ip", args...).CombinedOutput()
	if err != nil {
		if strings.Contains(string(output), "FIB table does not exist") {
			return ""
		}
		t.Fatalf("ip %s: %v\n%s", strings.Join(args, " "), err, output)
	}
	return strings.TrimSpace(string(output))
}

func policyRules(t *testing.T) map[string][]string {
	t.Helper()
	rules := map[string][]string{}
	for _, family := range []string{"-4", "-6"} {
		for line := range strings.Lines(ip(t, family, "rule", "show")) {
			if line = strings.TrimSpace(line); line != "" {
				rules[family] = append(rules[family], line)
			}
		}
	}
	return rules
}

func rulePriority(t *testing.T, rule string) int {
	t.Helper()
	field, _, _ := strings.Cut(rule, ":")
	priority, err := strconv.Atoi(field)
	if err != nil {
		t.Fatalf("rule %q: %v", rule, err)
	}
	return priority
}

func reachable(t *testing.T, target string) bool {
	t.Helper()
	address, err := url.Parse(target)
	if err != nil {
		t.Fatal(err)
	}
	conn, err := net.DialTimeout("tcp", address.Host, 2*time.Second)
	if err != nil {
		return false
	}
	_ = conn.Close()
	return true
}
