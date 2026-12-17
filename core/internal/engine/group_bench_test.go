package engine

import (
	"testing"

	"github.com/metacubex/mihomo/adapter"
	"github.com/metacubex/mihomo/adapter/outbound"

	"github.com/ipevel/MSeek/core/internal/admission"
)

func BenchmarkGetGroup(b *testing.B) {
	e, err := New(Options{HomeDir: testHome, Tun: admission.TunNone})
	if err != nil {
		b.Fatal(err)
	}
	defer e.Close()
	if _, err = e.Start(directProfile(0, "https://example.org/test")); err != nil {
		b.Fatal(err)
	}
	for b.Loop() {
		if _, err := e.GetGroup("PROXY", 0); err != nil {
			b.Fatal(err)
		}
	}
}

func TestGroupURLChangesOnReload(t *testing.T) {
	e := openEngine(t, admission.TunNone)
	for i, url := range []string{"https://example.org/first", "https://example.org/second"} {
		apply := e.Start
		if i > 0 {
			apply = e.Reload
		}
		if _, err := apply(directProfile(0, url)); err != nil {
			t.Fatal(err)
		}
		for range 2 {
			group, err := e.GetGroup("PROXY", 0)
			if err != nil || group.TestUrl != url {
				t.Fatalf("group: %v, %v", group, err)
			}
		}
	}
}

func TestFailedProbeOnlyMarksItsURL(t *testing.T) {
	proxy := adapter.NewProxy(outbound.NewDirect())
	const invalidURL = "://invalid"
	if _, err := proxy.URLTest(t.Context(), invalidURL, nil); err == nil {
		t.Fatal("invalid URL succeeded")
	}
	if !testedURL(proxy, invalidURL) || testedURL(proxy, "https://example.org/untested") {
		t.Fatal("failed and absent probes were not distinguished")
	}
}
