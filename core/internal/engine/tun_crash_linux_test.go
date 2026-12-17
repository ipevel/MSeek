//go:build linux && tuntest

package engine

import (
	"bufio"
	"bytes"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/tunclean"
)

const crashChildEnv = "MSEEK_TUN_CRASH_CHILD"

func TestCrashedTUN(t *testing.T) {
	if os.Getenv(crashChildEnv) == "1" {
		runCrashChild(t)
		return
	}
	requireTUNTestAsRoot(t)
	target := os.Getenv("MSEEK_TUN_TARGET")
	target6 := os.Getenv("MSEEK_TUN_TARGET6")
	if target == "" || target6 == "" {
		t.Fatal("MSEEK_TUN_TARGET and MSEEK_TUN_TARGET6 name the HTTP server outside the namespace, over IPv4 and IPv6")
	}
	pins := productPins()
	neighbours(t, pins)
	baseline := networkState(t)
	for _, url := range []string{target, target6} {
		if !reachable(t, url) {
			t.Fatalf("%s is out of reach before any TUN", url)
		}
	}
	restored := func(t *testing.T) {
		t.Helper()
		if state := networkState(t); state != baseline {
			t.Fatalf("after Clean:\n%s\nwant:\n%s", state, baseline)
		}
		for _, url := range []string{target, target6} {
			if body := plainGet(t, url); !strings.Contains(body, "through-tun") {
				t.Fatalf("%s: body = %q", url, body)
			}
		}
	}

	t.Run("killed", func(t *testing.T) {
		child := startCrashChild(t)
		child.signal(t, syscall.SIGKILL)
		child.wait()
		waitForDevice(t, pins.Device, false)
		left := policyRules(t)
		var leftRules []string
		for _, family := range []string{"-4", "-6"} {
			held := 0
			for _, rule := range left[family] {
				if pins.HoldsRule(rulePriority(t, rule)) {
					held++
					leftRules = append(leftRules, rule)
				}
			}
			if held == 0 {
				t.Fatalf("the crash left no ip %s rule from %d; the test no longer shows what Clean is for:\n%s",
					family, pins.RuleIndex, strings.Join(left[family], "\n"))
			}
		}
		if !strings.Contains(strings.Join(leftRules, "\n"), "unreachable") {
			t.Fatalf("strict-route left no unreachable rule:\n%s", strings.Join(leftRules, "\n"))
		}
		if reachable(t, target6) {
			t.Fatalf("%s is still in reach after the crash", target6)
		}

		if err := tunclean.Clean(pins); err != nil {
			t.Fatalf("Clean: %v", err)
		}
		restored(t)
		if err := tunclean.Clean(pins); err != nil {
			t.Fatalf("Clean again: %v", err)
		}
		restored(t)
	})

	t.Run("frozen", func(t *testing.T) {
		child := startCrashChild(t)
		child.signal(t, syscall.SIGSTOP)
		child.waitStopped(t)
		if reachable(t, target) {
			t.Fatalf("%s is in reach through a TUN nobody reads", target)
		}
		if err := tunclean.Clean(pins); err != nil {
			t.Fatalf("Clean: %v", err)
		}
		restored(t)
		child.signal(t, syscall.SIGKILL)
		child.wait()
		restored(t)
	})
}

func neighbours(t *testing.T, pins tunclean.Pins) {
	t.Helper()
	table := strconv.Itoa(pins.Table + 1)
	var undo [][]string
	t.Cleanup(func() {
		for i := len(undo) - 1; i >= 0; i-- {
			if output, err := exec.Command("ip", undo[i]...).CombinedOutput(); err != nil {
				t.Errorf("ip %s: %v\n%s", strings.Join(undo[i], " "), err, output)
			}
		}
	})
	for _, family := range []string{"-4", "-6"} {
		for _, priority := range []int{pins.RuleIndex - 1, pins.RuleIndex + tunclean.RuleSpan + 1} {
			rule := []string{family, "rule", "add", "priority", strconv.Itoa(priority), "lookup", table}
			ip(t, rule...)
			undo = append(undo, []string{family, "rule", "del", "priority", strconv.Itoa(priority), "lookup", table})
		}
	}
	for _, route := range [][]string{{"-4", "192.0.2.0/24"}, {"-6", "2001:db8::/32"}} {
		ip(t, route[0], "route", "add", "unreachable", route[1], "table", table)
		undo = append(undo, []string{route[0], "route", "del", "unreachable", route[1], "table", table})
	}
}

type crashChild struct {
	cmd    *exec.Cmd
	output *lockedBuffer
	once   sync.Once
}

func startCrashChild(t *testing.T) *crashChild {
	t.Helper()
	ready, readyWriter, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	defer ready.Close()
	child := &crashChild{output: &lockedBuffer{}}
	child.cmd = exec.Command(os.Args[0], "-test.run=^TestCrashedTUN$", "-test.count=1", "-test.timeout=5m")
	child.cmd.Env = append(os.Environ(), crashChildEnv+"=1", "TMPDIR="+t.TempDir())
	child.cmd.ExtraFiles = []*os.File{readyWriter}
	child.cmd.Stdout, child.cmd.Stderr = child.output, child.output
	child.cmd.WaitDelay = 5 * time.Second
	if err := child.cmd.Start(); err != nil {
		t.Fatal(err)
	}
	readyWriter.Close()
	t.Cleanup(func() {
		_ = child.cmd.Process.Kill()
		child.wait()
		if t.Failed() {
			t.Logf("child:\n%s", child.output.String())
		}
	})
	lines := make(chan string, 1)
	go func() {
		line, _ := bufio.NewReader(ready).ReadString('\n')
		lines <- strings.TrimSpace(line)
	}()
	select {
	case line := <-lines:
		if line != "ready" {
			t.Fatalf("the child did not bring its TUN up (%q):\n%s", line, child.output.String())
		}
	case <-time.After(time.Minute):
		t.Fatalf("the child did not bring its TUN up in a minute:\n%s", child.output.String())
	}
	return child
}

func (c *crashChild) signal(t *testing.T, signal syscall.Signal) {
	t.Helper()
	if err := c.cmd.Process.Signal(signal); err != nil {
		t.Fatal(err)
	}
}

func (c *crashChild) waitStopped(t *testing.T) {
	t.Helper()
	tasks := fmt.Sprintf("/proc/%d/task", c.cmd.Process.Pid)
	for deadline := time.Now().Add(10 * time.Second); ; {
		entries, err := os.ReadDir(tasks)
		if err != nil {
			t.Fatal(err)
		}
		stopped := 0
		for _, entry := range entries {
			stat, err := os.ReadFile(filepath.Join(tasks, entry.Name(), "stat"))
			if end := bytes.LastIndexByte(stat, ')'); err == nil && end >= 0 && end+2 < len(stat) &&
				(stat[end+2] == 'T' || stat[end+2] == 't') {
				stopped++
			}
		}
		if stopped == len(entries) {
			return
		}
		if time.Now().After(deadline) {
			t.Fatalf("%d of the child's %d threads stopped", stopped, len(entries))
		}
		time.Sleep(10 * time.Millisecond)
	}
}

func (c *crashChild) wait() {
	c.once.Do(func() { _ = c.cmd.Wait() })
}

func runCrashChild(t *testing.T) {
	pins := productPins()
	engine, err := New(Options{HomeDir: testHome, Tun: admission.TunOwned, Pins: pins})
	if err != nil {
		t.Fatal(err)
	}
	profile := admission.Profile{Config: []byte(fmt.Sprintf(`mode: rule
log-level: debug
ipv6: false
proxies: []
rules: ['MATCH,DIRECT']
tun:
  stack: %s
  dns-mode: disabled
`, firstStack())), Options: admission.RunOptions{TUN: true}}
	if _, err := engine.Start(profile); err != nil {
		t.Fatalf("Start with the TUN: %v", err)
	}
	waitForDevice(t, pins.Device, true)
	for deadline := time.Now().Add(10 * time.Second); ; {
		rules := policyRules(t)
		if heldRule(t, pins, rules["-4"]) && heldRule(t, pins, rules["-6"]) {
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("no rules from %d:\n%v", pins.RuleIndex, rules)
		}
		time.Sleep(50 * time.Millisecond)
	}
	ready := os.NewFile(3, "ready")
	if _, err := fmt.Fprintln(ready, "ready"); err != nil {
		t.Fatal(err)
	}
	time.Sleep(4 * time.Minute)
	t.Fatal("the parent never killed the child")
}

func heldRule(t *testing.T, pins tunclean.Pins, rules []string) bool {
	for _, rule := range rules {
		if pins.HoldsRule(rulePriority(t, rule)) {
			return true
		}
	}
	return false
}

type lockedBuffer struct {
	mu     sync.Mutex
	buffer bytes.Buffer
}

func (b *lockedBuffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buffer.Write(p)
}

func (b *lockedBuffer) String() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.buffer.String()
}
