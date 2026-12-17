package control

import (
	"context"
	"errors"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
)

type blockedCore struct {
	unlinked
	entered, release chan struct{}
	enter            sync.Once
	starts, stops    atomic.Int32
}

func (b *blockedCore) Start(admission.Profile) (*controlpb.CompositionReport, error) {
	b.starts.Add(1)
	b.enter.Do(func() { close(b.entered) })
	<-b.release
	return nil, nil
}

func (b *blockedCore) Stop() error { b.stops.Add(1); return nil }

type deadlineHost struct {
	fakeHost
	writes atomic.Int32
}

func (h *deadlineHost) Applied(*controlpb.StartRequest, func() bool) error {
	h.writes.Add(1)
	return nil
}

func TestExpiredRequestCannotStart(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked})
	defer d.Close()
	r := request(1, startRequest("proxies: []", nil))
	r.DeadlineUnixMs = time.Now().Add(-time.Second).UnixMilli()
	expectError(t, call(t, d, r), 1, CodeTimeout)
	if blocked.starts.Load() != 0 || d.unresponsive.Load() {
		t.Fatal("an expired request entered the engine or poisoned the host")
	}
}

func TestStopIntentSurvivesItsCallerTimeout(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked})
	defer d.Close()
	payload, _ := proto.Marshal(request(1, startRequest("proxies: []", nil)))
	first := make(chan []byte, 1)
	go func() { first <- d.Handle(context.Background(), peer.Identity{}, payload) }()
	<-blocked.entered
	ctx, cancel := context.WithTimeout(context.Background(), 1500*time.Millisecond)
	defer cancel()
	expectError(t, callAs(t, d, ctx, peer.Identity{}, request(2, stopRequest)), 2, CodeTimeout)
	if blocked.stops.Load() != 0 || d.unresponsive.Load() {
		t.Fatal("a cancelled queue entry ran or interrupted the preceding transaction")
	}
	close(blocked.release)
	expectError(t, decode(t, <-first), 1, CodeCancelled)
	if blocked.stops.Load() != 1 {
		t.Fatal("the late Start did not honor the owner's Stop intent")
	}
	expectOK(t, call(t, d, request(3, stopRequest)))
	if blocked.stops.Load() != 2 {
		t.Fatal("an explicit later Stop did not run")
	}
}

func TestMutationWithoutTimeToRunNeverStarts(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked})
	defer d.Close()
	for id, method := range []func(*controlpb.Request){startRequest("proxies: []", nil), stopRequest} {
		for _, milliseconds := range []uint32{1, 1200} {
			r := request(uint64(id+1), method)
			r.TimeoutMs = milliseconds
			expectError(t, call(t, d, r), uint64(id+1), CodeTimeout)
		}
	}
	if blocked.starts.Load() != 0 || blocked.stops.Load() != 0 || d.stopGeneration.Load() != 0 || d.unresponsive.Load() {
		t.Fatal("a mutation without the time to finish started")
	}
}

func applyWithin(t *testing.T, least time.Duration) {
	t.Helper()
	saved := minimumApply
	minimumApply = least
	t.Cleanup(func() { minimumApply = saved })
}

func TestMutationThatWaitedTooLongNeverStarts(t *testing.T) {
	applyWithin(t, minimumWork)
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked})
	defer d.Close()
	payload, _ := proto.Marshal(request(1, startRequest("proxies: []", nil)))
	first := make(chan []byte, 1)
	go func() { first <- d.Handle(context.Background(), peer.Identity{}, payload) }()
	<-blocked.entered
	second := request(2, startRequest("proxies: []", nil))
	second.TimeoutMs = 2500
	late := make(chan *controlpb.Response, 1)
	go func() { late <- call(t, d, second) }()
	time.Sleep(1300 * time.Millisecond)
	close(blocked.release)
	expectOK(t, decode(t, <-first))
	expectError(t, <-late, 2, CodeTimeout)
	if blocked.starts.Load() != 1 || d.unresponsive.Load() {
		t.Fatalf("starts=%d unresponsive=%v", blocked.starts.Load(), d.unresponsive.Load())
	}
}

func TestCancelledLifecycleOperationIsWithdrawnWhileQueued(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked, Host: &fakeHost{}})
	defer d.Close()
	payload, _ := proto.Marshal(request(1, startRequest("proxies: []", nil)))
	first := make(chan []byte, 1)
	go func() { first <- d.Handle(context.Background(), peer.Identity{}, payload) }()
	<-blocked.entered
	ctx, cancel := context.WithCancel(context.Background())
	suspended := make(chan error, 1)
	go func() { suspended <- d.SuspendContext(ctx) }()
	cancel()
	select {
	case err := <-suspended:
		if !errors.Is(err, context.Canceled) {
			t.Fatal(err)
		}
	case <-time.After(time.Second):
		t.Fatal("a cancelled suspend kept waiting for its turn")
	}
	close(blocked.release)
	expectOK(t, decode(t, <-first))
	if blocked.stops.Load() != 0 {
		t.Fatal("a withdrawn suspend stopped the core")
	}
}

func TestClosingDispatcherCancelsQueuedRequests(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked})
	first, second := make(chan []byte, 1), make(chan []byte, 1)
	payload, _ := proto.Marshal(request(1, startRequest("proxies: []", nil)))
	go func() { first <- d.Handle(context.Background(), peer.Identity{}, payload) }()
	<-blocked.entered
	other, _ := proto.Marshal(request(2, startRequest("proxies: []", nil)))
	go func() { second <- d.Handle(context.Background(), peer.Identity{}, other) }()
	d.Close()
	select {
	case response := <-second:
		expectError(t, decode(t, response), 2, CodeCancelled)
	case <-time.After(time.Second):
		t.Fatal("closing did not cancel queued work")
	}
	close(blocked.release)
	<-first
	if blocked.starts.Load() != 1 {
		t.Fatal("another start ran while closing")
	}
}

func TestHungStartCannotPersistLateOrAdmitAnotherMutation(t *testing.T) {
	applyWithin(t, minimumWork)
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	host := &deadlineHost{}
	hung := make(chan operation.Failure, 1)
	d := New(Options{Engine: blocked, Host: host, OnUnresponsive: func(f operation.Failure) { hung <- f }})
	defer d.Close()
	r := request(1, startRequest("proxies: []", nil))
	r.TimeoutMs = 1500
	expectError(t, call(t, d, r), 1, CodeTimeout)
	select {
	case <-hung:
	case <-time.After(time.Second):
		t.Fatal("the host recovery was not requested")
	}
	expectError(t, call(t, d, request(2, stopRequest)), 2, CodeUnresponsive)
	close(blocked.release)
	time.Sleep(30 * time.Millisecond)
	if host.writes.Load() != 0 || blocked.stops.Load() != 0 {
		t.Fatalf("late mutation: persisted=%d stops=%d", host.writes.Load(), blocked.stops.Load())
	}
}

func TestPoisonedRuntimeDoesNotRunLateRollbackOrPersistence(t *testing.T) {
	blocked, host := &blockedCore{}, &deadlineHost{}
	d := New(Options{Engine: blocked, Host: host})
	defer d.Close()
	ctx := context.WithValue(context.Background(), intentKey{}, requestIntent{generation: 0})
	d.stopGeneration.Store(1)
	d.unresponsive.Store(true)
	if err := d.commitApplied(ctx, &controlpb.StartRequest{}); !errors.Is(err, operation.ErrUnresponsive) {
		t.Fatal(err)
	}
	if blocked.stops.Load() != 0 || host.writes.Load() != 0 {
		t.Fatal("poisoned runtime was reused")
	}
}

func TestRequestDeadlineDoesNotExpireItsSubscription(t *testing.T) {
	d := New(Options{Engine: &sampler{}})
	defer d.Close()
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	r := request(1, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_SubscribeTraffic{SubscribeTraffic: &controlpb.SubscribeTrafficRequest{}}
	})
	r.TimeoutMs = 40
	id := callAs(t, d, ctx, peer.Identity{}, r).GetSubscribe().GetSubscriptionId()
	if id == 0 {
		t.Fatal("subscription not created")
	}
	time.Sleep(60 * time.Millisecond)
	response := call(t, d, request(2, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_PollEvents{PollEvents: &controlpb.PollEventsRequest{SubscriptionId: id}}
	}))
	if response.GetPollEvents() == nil {
		t.Fatalf("subscription died with its request: %v", response)
	}
}

type slowParser struct {
	unlinked
	running, most, parsed atomic.Int32
}

func (p *slowParser) enter() func() {
	if now := p.running.Add(1); now > p.most.Load() {
		p.most.Store(now)
	}
	return func() { p.running.Add(-1) }
}

func (p *slowParser) InspectSource([]byte, string) (*controlpb.InspectSourceResponse, error) {
	defer p.enter()()
	time.Sleep(1300 * time.Millisecond)
	p.parsed.Add(1)
	return &controlpb.InspectSourceResponse{}, nil
}

func (p *slowParser) SelectProxy(string, string) error {
	defer p.enter()()
	return nil
}

func inspectSource(r *controlpb.Request) {
	r.Method = &controlpb.Request_InspectSource{InspectSource: &controlpb.InspectSourceRequest{Yaml: "proxies: []"}}
}

func selectProxy(r *controlpb.Request) {
	r.Method = &controlpb.Request_SelectProxy{SelectProxy: &controlpb.SelectProxyRequest{Group: "g", Proxy: "p"}}
}

func TestLateReadIsDroppedWithoutReplacingTheHost(t *testing.T) {
	parser := &slowParser{}
	hung := make(chan operation.Failure, 1)
	d := New(Options{Engine: parser, OnUnresponsive: func(f operation.Failure) { hung <- f }})
	defer d.Close()
	r := request(9, inspectSource)
	r.TimeoutMs = 1400
	expectError(t, call(t, d, r), 9, CodeTimeout)
	expectOK(t, call(t, d, request(10, selectProxy)))
	if parser.parsed.Load() != 1 || parser.most.Load() != 1 {
		t.Fatalf("parsed %d, ran %d at once", parser.parsed.Load(), parser.most.Load())
	}
	select {
	case failure := <-hung:
		t.Fatalf("the host was replaced for %s", failure.Method)
	case <-time.After(300 * time.Millisecond):
	}
	if d.unresponsive.Load() || call(t, d, request(11, getInfo)).GetGetInfo() == nil {
		t.Fatal("the dispatcher stopped answering after a late read")
	}
}

type slowGroups struct{ unlinked }

func (slowGroups) ListGroups(controlpb.GroupSort, bool) ([]*controlpb.ProxyGroup, error) {
	time.Sleep(100 * time.Millisecond)
	return nil, nil
}

func TestAReadInAHurryDoesNotReplaceTheHost(t *testing.T) {
	hung := make(chan operation.Failure, 1)
	d := New(Options{Engine: slowGroups{}, OnUnresponsive: func(f operation.Failure) { hung <- f }})
	defer d.Close()
	r := request(9, func(r *controlpb.Request) {
		r.Method = &controlpb.Request_ListGroups{ListGroups: &controlpb.ListGroupsRequest{}}
	})
	r.TimeoutMs = 10
	expectError(t, call(t, d, r), 9, CodeTimeout)
	select {
	case failure := <-hung:
		t.Fatalf("the host was replaced for %s", failure.Method)
	case <-time.After(300 * time.Millisecond):
	}
	if d.unresponsive.Load() || call(t, d, request(10, getInfo)).GetGetInfo() == nil {
		t.Fatal("the dispatcher stopped answering after a hurried read")
	}
}

func TestSchedule(t *testing.T) {
	d := New(Options{Engine: unlinked{}})
	defer d.Close()
	listGroups := func(r *controlpb.Request) {
		r.Method = &controlpb.Request_ListGroups{ListGroups: &controlpb.ListGroupsRequest{}}
	}
	for _, test := range []struct {
		name          string
		method        func(*controlpb.Request)
		budget        time.Duration
		reads         bool
		grace, least  time.Duration
		watchdogAfter time.Duration
	}{
		{"short inspect", inspectSource, 1400 * time.Millisecond, false, 55*time.Second - 1120*time.Millisecond, time.Second, 55 * time.Second},
		{"full inspect", inspectSource, 55 * time.Second, false, 5 * time.Second, time.Second, 55 * time.Second},
		{"start", startRequest("proxies: []", nil), 55 * time.Second, false, 0, 20 * time.Second, 50 * time.Second},
		{"reload", reloadRequest("proxies: []", nil), 30 * time.Second, false, 0, 20 * time.Second, 25 * time.Second},
		{"stop", stopRequest, 25 * time.Second, false, 0, time.Second, 20 * time.Second},
		{"select", selectProxy, 12 * time.Second, false, 0, time.Second, 9600 * time.Millisecond},
		{"list groups", listGroups, 12 * time.Second, true, 2400 * time.Millisecond, 0, 12 * time.Second},
		{"hurried list groups", listGroups, 10 * time.Millisecond, true, 12*time.Second - 8*time.Millisecond, 0, 12 * time.Second},
	} {
		executor, margin, grace, least := d.schedule(request(1, test.method), test.budget)
		if (executor == d.reads) != test.reads || grace != test.grace || least != test.least {
			t.Errorf("%s: reads %v, grace %v, least %v", test.name, executor == d.reads, grace, least)
		}
		if after := test.budget - margin + grace; after != test.watchdogAfter {
			t.Errorf("%s: the watchdog fires after %v, want %v", test.name, after, test.watchdogAfter)
		}
	}
}

func TestApplyNeedsARealisticBudget(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	close(blocked.release)
	d := New(Options{Engine: blocked})
	defer d.Close()
	for id, method := range []func(*controlpb.Request){startRequest("proxies: []", nil), reloadRequest("proxies: []", nil)} {
		r := request(uint64(id+1), method)
		r.TimeoutMs = 15_000
		expectError(t, call(t, d, r), uint64(id+1), CodeTimeout)
	}
	if blocked.starts.Load() != 0 || d.unresponsive.Load() {
		t.Fatal("a start with 12 s left entered the core")
	}
	r := request(3, startRequest("proxies: []", nil))
	r.TimeoutMs = 26_000
	expectOK(t, call(t, d, r))
	if blocked.starts.Load() != 1 {
		t.Fatal("a start with time enough did not run")
	}
}

func TestWaitReturnsOnceTheWorkInTheCoreDid(t *testing.T) {
	blocked := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: blocked})
	first := make(chan []byte, 1)
	payload, _ := proto.Marshal(request(1, startRequest("proxies: []", nil)))
	go func() { first <- d.Handle(context.Background(), peer.Identity{}, payload) }()
	<-blocked.entered
	d.Close()
	waited := make(chan struct{})
	go func() {
		d.Wait()
		close(waited)
	}()
	select {
	case <-waited:
		t.Fatal("Wait returned while the Start was in the core")
	case <-time.After(100 * time.Millisecond):
	}
	close(blocked.release)
	select {
	case <-waited:
	case <-time.After(time.Second):
		t.Fatal("Wait did not return after the Start")
	}
	<-first
}

func TestALateClaimDoesNotReplaceTheHost(t *testing.T) {
	hung := make(chan operation.Failure, 1)
	host := &fakeHost{owner: "owner", claimTakes: 1200 * time.Millisecond}
	d := New(Options{Engine: unlinked{}, HostMethods: true, Host: host,
		OnUnresponsive: func(f operation.Failure) { hung <- f }})
	defer d.Close()
	r := request(9, claimRequest)
	r.TimeoutMs = 1300
	expectError(t, callAs(t, d, context.Background(), peer.Identity{UserID: "intruder"}, r), 9, CodeTimeout)
	select {
	case failure := <-hung:
		t.Fatalf("the host was replaced for %s", failure.Method)
	case <-time.After(500 * time.Millisecond):
	}
	if d.unresponsive.Load() || call(t, d, request(10, getInfo)).GetGetInfo() == nil {
		t.Fatal("the dispatcher stopped answering after a late claim")
	}
}

type slowStop struct{ unlinked }

func (slowStop) Stop() error { time.Sleep(1200 * time.Millisecond); return nil }

func TestALateTakeOverReplacesTheHost(t *testing.T) {
	hung := make(chan operation.Failure, 1)
	d := New(Options{Engine: slowStop{}, HostMethods: true, Host: &fakeHost{owner: "owner"},
		OnUnresponsive: func(f operation.Failure) { hung <- f }})
	defer d.Close()
	r := request(9, takeOverRequest)
	r.TimeoutMs = 1300
	expectError(t, callAs(t, d, context.Background(), peer.Identity{UserID: "admin"}, r), 9, CodeTimeout)
	select {
	case <-hung:
	case <-time.After(2 * time.Second):
		t.Fatal("a late take-over left the host in place")
	}
}

func (*blockedCore) Status() *controlpb.GetStatusResponse {
	return &controlpb.GetStatusResponse{State: controlpb.RunState_RUN_STATE_STARTING}
}

func TestStatusDuringSlowStart(t *testing.T) {
	slow := &blockedCore{entered: make(chan struct{}), release: make(chan struct{})}
	d := New(Options{Engine: slow})
	defer d.Close()
	defer close(slow.release)
	payload, _ := proto.Marshal(request(1, startRequest("proxies: []", nil)))
	go d.Handle(t.Context(), peer.Identity{}, payload)
	<-slow.entered
	ctx, cancel := context.WithTimeout(t.Context(), time.Second)
	defer cancel()
	status := callAs(t, d, ctx, peer.Identity{}, request(2, getStatus)).GetGetStatus()
	if status.GetState() != controlpb.RunState_RUN_STATE_STARTING || d.unresponsive.Load() {
		t.Fatal("status unavailable during start")
	}
}

func TestBusyIsRetryable(t *testing.T) {
	failure := engineFailure(engine.ErrBusy).GetError()
	if failure.Code != "busy" || !failure.Retryable {
		t.Fatalf("busy: %v", failure)
	}
}
