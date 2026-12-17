package engine

import (
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"testing"
	"time"

	C "github.com/metacubex/mihomo/constant"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/geodata/geodatatest"
)

var testHome string

const helperEnv = "MSEEK_ENGINE_HELPER"

var noTUN = admission.Host{Tun: admission.TunNone}

func TestMain(m *testing.M) {
	if os.Getenv(helperEnv) != "" {
		runHelper()
		return
	}
	dir, err := os.MkdirTemp("", "md-engine-")
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	testHome = dir
	C.SetHomeDir(dir)
	if err := geodatatest.Write(dir); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	code := m.Run()
	_ = os.RemoveAll(dir)
	os.Exit(code)
}

func runHelper() {
	home, err := os.MkdirTemp("", "md-engine-helper-")
	if err == nil {
		defer os.RemoveAll(home)
		var engine *Engine
		if engine, err = New(Options{HomeDir: home, Tun: admission.TunNone}); err == nil {
			engine.Close()
		}
	}
	if err != nil {
		fmt.Println("refused:", err)
		os.Exit(3)
	}
	fmt.Println("opened")
}

func openEngine(t *testing.T, mode admission.TunMode) *Engine {
	t.Helper()
	engine, err := New(Options{HomeDir: testHome, Tun: mode})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { engine.Close() })
	return engine
}

func eventually(condition func() bool) bool {
	deadline := time.Now().Add(5 * time.Second)
	for !condition() {
		if time.Now().After(deadline) {
			return false
		}
		time.Sleep(time.Millisecond)
	}
	return true
}

func target(t *testing.T) *httptest.Server {
	t.Helper()
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/generate_204" {
			w.WriteHeader(http.StatusNoContent)
			return
		}
		_, _ = w.Write([]byte("hello through mihomo"))
	}))
	t.Cleanup(server.Close)
	return server
}

func directProfile(mixedPort int, testURL string, extra ...string) admission.Profile {
	source := fmt.Sprintf(`mixed-port: %d
mode: rule
log-level: info
proxies:
  - {name: direct-a, type: direct}
  - {name: direct-b, type: direct}
proxy-groups:
  - name: PROXY
    type: select
    url: %s
    proxies: [direct-a, direct-b]
rules:
  - MATCH,PROXY
%s`, mixedPort, testURL, strings.Join(extra, "\n"))
	return admission.Profile{Config: []byte(source)}
}
