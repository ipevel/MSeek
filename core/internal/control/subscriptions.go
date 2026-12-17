package control

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"sync"
	"sync/atomic"
	"time"

	"google.golang.org/protobuf/encoding/protowire"
	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/peer"
)

const (
	subscriptionTTL  = 30 * time.Second
	maxSubscriptions = 64
	samplePeriod     = time.Second
	maxPollBytes     = 4 << 20
	maxSnapshotBytes = maxPollBytes
)

type topic int

const (
	topicLogs topic = iota
	topicTraffic
	topicConnections
)

var capacity = map[topic]int{topicLogs: 1024, topicTraffic: 600, topicConnections: 4}

var (
	errUnknownSubscription  = errors.New("unknown or expired subscription")
	errTooManySubscriptions = errors.New("too many subscriptions")
)

type ring struct {
	items      []*controlpb.Event
	head, size int
}

func (r *ring) push(event *controlpb.Event) bool {
	if r.size == len(r.items) {
		r.items[r.head] = event
		r.head = (r.head + 1) % len(r.items)
		return true
	}
	r.items[(r.head+r.size)%len(r.items)] = event
	r.size++
	return false
}

func (r *ring) peek() *controlpb.Event { return r.items[r.head] }

func (r *ring) pop() {
	r.items[r.head] = nil
	r.head = (r.head + 1) % len(r.items)
	r.size--
}

type subscription struct {
	owner    string
	topic    topic
	minLevel controlpb.LogLevel
	buffer   ring
	dropped  uint64
	lastPoll time.Time
	detach   func() bool
}

func (s *subscription) push(event *controlpb.Event) {
	if s.buffer.push(event) {
		s.dropped++
	}
}

type subscriptions struct {
	engine Engine
	now    func() time.Time
	period time.Duration

	mu           sync.Mutex
	byID         map[uint64]*subscription
	pumping      bool
	stopPump     chan struct{}
	pumpDone     chan struct{}
	stopLogs     func()
	logsStarting bool
	minLogLevel  atomic.Int32
}

func newSubscriptions(engine Engine) *subscriptions {
	s := &subscriptions{engine: engine, now: time.Now, period: samplePeriod, byID: map[uint64]*subscription{}}
	s.updateLogLevelLocked()
	return s
}

func (s *subscriptions) subscribe(ctx context.Context, caller peer.Identity, kind topic, level controlpb.LogLevel) (uint64, error) {
	s.mu.Lock()
	s.sweepLocked()
	if len(s.byID) >= maxSubscriptions {
		s.mu.Unlock()
		return 0, errTooManySubscriptions
	}
	id := s.newIDLocked()
	sub := &subscription{
		owner:    caller.UserID,
		topic:    kind,
		minLevel: level,
		buffer:   ring{items: make([]*controlpb.Event, capacity[kind])},
		lastPoll: s.now(),
	}
	sub.detach = context.AfterFunc(ctx, func() { s.remove(id) })
	s.byID[id] = sub
	s.updateLogLevelLocked()
	startLogs := kind == topicLogs && s.stopLogs == nil && !s.logsStarting
	s.logsStarting = s.logsStarting || startLogs
	if !s.pumping {
		s.pumping = true
		s.stopPump = make(chan struct{})
		s.pumpDone = make(chan struct{})
		go s.pump(s.stopPump, s.pumpDone)
	}
	s.mu.Unlock()
	if startLogs {
		s.attachLogs()
	}
	return id, nil
}

func (s *subscriptions) attachLogs() {
	stop := s.engine.WatchLogs(s.onLog)
	s.mu.Lock()
	s.logsStarting = false
	if s.stopLogs == nil && s.hasLogsLocked() {
		s.stopLogs, stop = stop, nil
	}
	s.mu.Unlock()
	if stop != nil {
		stop()
	}
}

func (s *subscriptions) updateLogLevelLocked() {
	level := controlpb.LogLevel_LOG_LEVEL_ERROR + 1
	for _, sub := range s.byID {
		if sub.topic == topicLogs {
			level = min(level, sub.minLevel)
		}
	}
	s.minLogLevel.Store(int32(level))
}

func (s *subscriptions) hasLogsLocked() bool {
	return s.minLogLevel.Load() <= int32(controlpb.LogLevel_LOG_LEVEL_ERROR)
}

func (s *subscriptions) newIDLocked() uint64 {
	for {
		var raw [8]byte
		_, _ = rand.Read(raw[:])
		id := binary.LittleEndian.Uint64(raw[:]) & (1<<53 - 1)
		if _, taken := s.byID[id]; id != 0 && !taken {
			return id
		}
	}
}

func (s *subscriptions) poll(caller peer.Identity, id uint64, maxEvents uint32) ([]*controlpb.Event, uint64, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sweepLocked()
	sub, ok := s.byID[id]
	if !ok || sub.owner != caller.UserID {
		return nil, 0, errUnknownSubscription
	}
	sub.lastPoll = s.now()
	count := sub.buffer.size
	if maxEvents != 0 {
		count = min(count, int(maxEvents))
	}
	events := make([]*controlpb.Event, 0, count)
	size := 0
	for len(events) < count {
		event := sub.buffer.peek()
		size += proto.Size(event)
		if len(events) > 0 && size > maxPollBytes {
			break
		}
		events = append(events, event)
		sub.buffer.pop()
	}
	dropped := sub.dropped
	sub.dropped = 0
	return events, dropped, nil
}

func (s *subscriptions) unsubscribe(caller peer.Identity, id uint64) error {
	s.mu.Lock()
	sub, ok := s.byID[id]
	if !ok || sub.owner != caller.UserID {
		s.mu.Unlock()
		return errUnknownSubscription
	}
	s.mu.Unlock()
	s.remove(id)
	return nil
}

func (s *subscriptions) remove(id uint64) {
	s.mu.Lock()
	if sub, ok := s.byID[id]; ok {
		sub.detach()
		delete(s.byID, id)
	}
	stop := s.releaseLogsLocked()
	s.mu.Unlock()
	stop()
}

func (s *subscriptions) sweepLocked() {
	changed := false
	deadline := s.now().Add(-subscriptionTTL)
	for id, sub := range s.byID {
		if sub.lastPoll.Before(deadline) {
			sub.detach()
			delete(s.byID, id)
			changed = true
		}
	}
	if changed {
		s.updateLogLevelLocked()
	}
}

func (s *subscriptions) releaseLogsLocked() func() {
	s.updateLogLevelLocked()
	if s.stopLogs == nil || s.hasLogsLocked() {
		return func() {}
	}
	stop := s.stopLogs
	s.stopLogs = nil
	return stop
}

func (s *subscriptions) onLog(entry *controlpb.LogEntry) {
	if int32(entry.Level) < s.minLogLevel.Load() {
		return
	}
	event := &controlpb.Event{Payload: &controlpb.Event_Log{Log: entry}}
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, sub := range s.byID {
		if sub.topic == topicLogs && entry.Level >= sub.minLevel {
			sub.push(event)
		}
	}
}

func (s *subscriptions) pump(stop <-chan struct{}, done chan<- struct{}) {
	defer close(done)
	ticker := time.NewTicker(s.period)
	defer ticker.Stop()
	for {
		select {
		case <-stop:
			return
		case <-ticker.C:
		}
		s.mu.Lock()
		s.sweepLocked()
		release := s.releaseLogsLocked()
		if len(s.byID) == 0 {
			s.pumping = false
			s.mu.Unlock()
			release()
			return
		}
		wanted := map[topic]bool{}
		for _, sub := range s.byID {
			wanted[sub.topic] = true
		}
		s.mu.Unlock()
		release()

		samples := map[topic]*controlpb.Event{}
		if wanted[topicTraffic] {
			samples[topicTraffic] = &controlpb.Event{Payload: &controlpb.Event_Traffic{Traffic: s.engine.Traffic()}}
		}
		if wanted[topicConnections] {
			snapshot := capSnapshot(s.engine.Connections(), maxSnapshotBytes)
			samples[topicConnections] = &controlpb.Event{Payload: &controlpb.Event_Connections{Connections: snapshot}}
		}
		s.mu.Lock()
		for _, sub := range s.byID {
			if event, ok := samples[sub.topic]; ok {
				sub.push(event)
			}
		}
		s.mu.Unlock()
	}
}

func capSnapshot(snapshot *controlpb.ConnectionSnapshot, limit int) *controlpb.ConnectionSnapshot {
	size := 0
	for i, connection := range snapshot.GetConnections() {
		size += protowire.SizeTag(1) + protowire.SizeBytes(proto.Size(connection))
		if size > limit {
			return &controlpb.ConnectionSnapshot{Connections: snapshot.Connections[:i]}
		}
	}
	return snapshot
}

func (s *subscriptions) close() {
	s.mu.Lock()
	for id, sub := range s.byID {
		sub.detach()
		delete(s.byID, id)
	}
	stopLogs := s.releaseLogsLocked()
	var stopPump chan struct{}
	var pumpDone chan struct{}
	if s.pumping {
		s.pumping = false
		stopPump, pumpDone = s.stopPump, s.pumpDone
	}
	s.mu.Unlock()
	stopLogs()
	if stopPump != nil {
		close(stopPump)
		<-pumpDone
	}
}
