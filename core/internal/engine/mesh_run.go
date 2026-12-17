package engine

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"sync"

	"github.com/metacubex/mihomo/adapter"
	C "github.com/metacubex/mihomo/constant"
	"github.com/metacubex/mihomo/log"

	"github.com/ipevel/MSeek/core/internal/compose"
)

var meshKinds = []string{"tailscale", "zerotier", "easytier"}

type meshOutbound struct {
	name        string
	adapter     C.ProxyAdapter
	fingerprint string

	mu       sync.Mutex
	id       string
	startErr error
}

func (m *meshOutbound) setID(id string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.id = id
}

func (m *meshOutbound) meshID() string {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.id
}

func (m *meshOutbound) setStartErr(err error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.startErr = err
}

func (m *meshOutbound) lastStartErr() error {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.startErr
}

var startMesh = func(outbound C.ProxyAdapter) error {
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	conn, err := outbound.DialContext(ctx, &C.Metadata{NetWork: C.TCP, Host: "mesh.invalid", DstPort: 9})
	if conn != nil {
		_ = conn.Close()
	}
	if err == nil || errors.Is(err, context.Canceled) {
		return nil
	}
	return err
}

func meshFingerprints(doc map[string]any) (names []string, fingerprints map[string]string) {
	fingerprints = map[string]string{}
	items, _ := doc["proxies"].([]any)
	for _, item := range items {
		proxy, ok := item.(map[string]any)
		if !ok {
			continue
		}
		name, _ := proxy["name"].(string)
		kind, _ := proxy["type"].(string)
		if name == "" || !slices.Contains(meshKinds, kind) {
			continue
		}
		data, err := json.Marshal(proxy)
		if err != nil {
			continue
		}
		names = append(names, name)
		fingerprints[name] = string(data)
	}
	return names, fingerprints
}

type meshRun struct {
	order    []string
	next     map[string]*meshOutbound
	fresh    []*meshOutbound
	replaced []C.ProxyAdapter
	networks []string
}

func (e *Engine) adoptMesh(admitted *admittedConfig) *meshRun {
	order, fingerprints := meshFingerprints(admitted.doc)
	ids := map[string]string{}
	networks := map[string]bool{}
	for _, mesh := range admitted.report.GetMesh() {
		ids[mesh.GetName()] = mesh.GetId()
		networks[mesh.GetName()] = mesh.GetSourceId() == ""
	}
	run := &meshRun{next: map[string]*meshOutbound{}, networks: admitted.networks}
	e.meshMu.Lock()
	running := e.mesh
	e.meshMu.Unlock()
	kept := map[string]bool{}
	for _, name := range order {
		proxy, ok := admitted.cfg.Proxies[name].(*adapter.Proxy)
		if !ok {
			continue
		}
		run.order = append(run.order, name)
		if old := running[name]; old != nil && old.fingerprint == fingerprints[name] {
			parsed := proxy.ProxyAdapter
			proxy.ProxyAdapter = old.adapter
			_ = parsed.Close()
			old.setID(ids[name])
			run.next[name] = old
			kept[name] = true
			continue
		}
		outbound := &meshOutbound{name: name, adapter: proxy.ProxyAdapter, fingerprint: fingerprints[name], id: ids[name]}
		run.next[name] = outbound
		if networks[name] {
			run.fresh = append(run.fresh, outbound)
		}
	}
	for name, old := range running {
		if !kept[name] {
			run.replaced = append(run.replaced, old.adapter)
		}
	}
	return run
}

func closeReplaced(run *meshRun) {
	for _, outbound := range run.replaced {
		_ = outbound.Close()
	}
}

func (e *Engine) runMesh(run *meshRun) {
	e.meshMu.Lock()
	e.mesh, e.meshOrder = run.next, run.order
	e.meshMu.Unlock()
	if run.networks != nil {
		pruneMeshState(e.home, run.networks)
	}
	start := startMesh
	for _, outbound := range run.fresh {
		e.meshStarts.Go(func() {
			if err := start(outbound.adapter); err != nil {
				log.Warnln("[engine] mesh outbound %s did not start: %s", outbound.name, err)
				outbound.setStartErr(err)
			}
		})
	}
}

func (e *Engine) closeMesh() {
	e.meshMu.Lock()
	running := e.mesh
	e.mesh, e.meshOrder = nil, nil
	e.meshMu.Unlock()
	for _, outbound := range running {
		_ = outbound.adapter.Close()
	}
	e.meshStarts.Wait()
}

func (e *Engine) meshOutbounds() []*meshOutbound {
	e.meshMu.Lock()
	defer e.meshMu.Unlock()
	out := make([]*meshOutbound, 0, len(e.meshOrder))
	for _, name := range e.meshOrder {
		out = append(out, e.mesh[name])
	}
	return out
}

func (e *Engine) meshOutbound(name string) *meshOutbound {
	e.meshMu.Lock()
	defer e.meshMu.Unlock()
	return e.mesh[name]
}

func pruneMeshState(home string, keep []string) {
	root := filepath.Join(home, compose.MeshStateRoot)
	entries, err := os.ReadDir(root)
	if err != nil {
		if !errors.Is(err, os.ErrNotExist) {
			log.Warnln("[engine] mesh state: %s", err)
		}
		return
	}
	for _, entry := range entries {
		name := entry.Name()
		if !entry.IsDir() || !compose.IsNetworkID(name) || slices.Contains(keep, name) {
			continue
		}
		if err := os.RemoveAll(filepath.Join(root, name)); err != nil {
			log.Warnln("[engine] mesh state of %s: %s", name, err)
		}
	}
}
