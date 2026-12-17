package power

import (
	"net"
	"net/netip"
	"sync"
	"time"
)

const (
	Suspend         = uint32(4)
	ResumeCritical  = uint32(6)
	ResumeUser      = uint32(7)
	ResumeAutomatic = uint32(18)
)

type Event struct {
	Cycle    uint64
	Sleeping bool
}

type Queue struct {
	mu          sync.Mutex
	latest      Event
	initialized bool
	lastResume  time.Time
	now         func() time.Time
	changed     chan struct{}
}

func NewQueue() *Queue { return &Queue{now: time.Now, changed: make(chan struct{}, 1)} }

func (q *Queue) Changed() <-chan struct{} { return q.changed }

func (q *Queue) Latest() Event {
	q.mu.Lock()
	defer q.mu.Unlock()
	return q.latest
}

func (q *Queue) Publish(kind uint32) {
	q.mu.Lock()
	defer q.mu.Unlock()
	next := q.latest
	switch kind {
	case Suspend:
		if q.initialized && next.Sleeping {
			return
		}
		next.Cycle++
		next.Sleeping = true
	case ResumeAutomatic, ResumeUser, ResumeCritical:
		if q.initialized && !next.Sleeping {
			if kind != ResumeCritical || q.now().Sub(q.lastResume) < 2*time.Second {
				return
			}
			next.Cycle++
		} else if !q.initialized {
			next.Cycle++
		}
		next.Sleeping = false
		q.lastResume = q.now()
	default:
		return
	}
	q.initialized = true
	q.latest = next
	select {
	case q.changed <- struct{}{}:
	default:
	}
}

func NetworkAvailable() bool {
	interfaces, err := net.Interfaces()
	if err != nil {
		return false
	}
	for _, iface := range interfaces {
		if iface.Flags&net.FlagUp == 0 || iface.Flags&net.FlagLoopback != 0 {
			continue
		}
		addresses, err := iface.Addrs()
		if err != nil {
			continue
		}
		for _, address := range addresses {
			prefix, err := netip.ParsePrefix(address.String())
			if err == nil && prefix.Addr().IsGlobalUnicast() {
				return true
			}
		}
	}
	return false
}
