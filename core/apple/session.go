//go:build cgo

package main

import (
	"context"
	"encoding/json"
	"errors"
	"net"
	"sync"
	"time"

	"github.com/openweir/subconv/rules"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
	"google.golang.org/protobuf/encoding/protowire"
	"google.golang.org/protobuf/reflect/protoreflect"
)

type session struct {
	engine     *engine.Engine
	dispatcher *control.Dispatcher
	ctx        context.Context
	cancel     context.CancelFunc
	configured func()
	contact    func()
}

var (
	lifecycle sync.Mutex
	mu        sync.RWMutex
	current   *session
)

func attach(fd int, home string, includeAllNetworks bool) error {
	defer operation.Guard("attach_tunnel", 50*time.Second, operation.Terminate)()
	lifecycle.Lock()
	defer lifecycle.Unlock()
	mu.RLock()
	attached := current != nil
	mu.RUnlock()
	if attached {
		return errors.New("a tunnel is already attached")
	}
	core, err := engine.New(engine.Options{
		HomeDir:            home,
		Tun:                admission.TunFD,
		TunFD:              fd,
		IncludeAllNetworks: includeAllNetworks,
		TemplateHosts:      rules.DefaultHosts(),
	})
	if err != nil {
		return err
	}
	ctx, cancel := context.WithCancel(context.Background())
	opened := &session{
		engine:     core,
		dispatcher: control.New(control.Options{Engine: core, OnUnresponsive: operation.Terminate}),
		ctx:        ctx,
		cancel:     cancel,
	}
	opened.contact, opened.configured = guardInitialConfiguration(2*time.Minute, func() bool {
		return core.State() == controlpb.RunState_RUN_STATE_RUNNING
	}, operation.Terminate)
	mu.Lock()
	current = opened
	mu.Unlock()
	return nil
}

func detach() {
	guard := operation.Guard("detach_tunnel", detachLimit, operation.Terminate)
	defer func() { guard() }()
	lifecycle.Lock()
	defer lifecycle.Unlock()
	mu.RLock()
	detaching := current
	mu.RUnlock()
	if detaching == nil {
		return
	}
	detaching.cancel()
	detaching.configured()
	mu.Lock()
	current = nil
	mu.Unlock()
	detaching.dispatcher.Close()
	guard()
	detaching.dispatcher.Wait()
	guard = operation.Guard("detach_tunnel", detachLimit, operation.Terminate)
	_ = detaching.engine.Close()
}

const detachLimit = 20 * time.Second

func handle(request []byte) []byte {
	mu.RLock()
	defer mu.RUnlock()
	if current == nil {
		return control.EncodeFailure(0, control.CodeNotRunning, "the extension has no tunnel attached")
	}
	if configures(request) {
		current.contact()
	}
	response := current.dispatcher.Handle(current.ctx, peer.Identity{}, request)
	if current.engine.State() == controlpb.RunState_RUN_STATE_RUNNING {
		current.configured()
	}
	return response
}

var configuring = requestFields("inspect_source", "validate", "start")

func requestFields(names ...protoreflect.Name) map[protowire.Number]bool {
	fields := (&controlpb.Request{}).ProtoReflect().Descriptor().Fields()
	numbers := make(map[protowire.Number]bool, len(names))
	for _, name := range names {
		numbers[fields.ByName(name).Number()] = true
	}
	return numbers
}

func configures(request []byte) bool {
	for len(request) > 0 {
		number, kind, n := protowire.ConsumeTag(request)
		if n < 0 {
			return false
		}
		if configuring[number] {
			return true
		}
		request = request[n:]
		n = protowire.ConsumeFieldValue(number, kind, request)
		if n < 0 {
			return false
		}
		request = request[n:]
	}
	return false
}

type network struct {
	IPv4Address      string `json:"ipv4_address"`
	IPv4SubnetMask   string `json:"ipv4_subnet_mask"`
	IPv6Address      string `json:"ipv6_address"`
	IPv6PrefixLength int    `json:"ipv6_prefix_length"`
	DNSServer        string `json:"dns_server"`
	MTU              uint32 `json:"mtu"`
}

func networkJSON() []byte {
	fd := admission.FDNetwork
	data, err := json.Marshal(network{
		IPv4Address:      fd.Inet4.Addr().String(),
		IPv4SubnetMask:   net.IP(net.CIDRMask(fd.Inet4.Bits(), 32)).String(),
		IPv6Address:      fd.Inet6.Addr().String(),
		IPv6PrefixLength: fd.Inet6.Bits(),
		DNSServer:        fd.DNSServer().String(),
		MTU:              fd.MTU,
	})
	if err != nil {
		panic(err)
	}
	return data
}
