package logind

import (
	"context"
	"errors"
	"io"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"
)

type Inhibitor interface {
	Close() error
}

var (
	ErrNoUser    = errors.New("logind tracks no such user")
	ErrNoSession = errors.New("the process belongs to no logind session")
)

type Session struct {
	ID     string
	UID    uint32
	Class  string
	State  string
	Remote bool
}

func (s Session) SignedIn() bool {
	return strings.HasPrefix(s.Class, "user") && s.State != "closing"
}

func (s Session) ActiveLocal() bool {
	return s.Class == "user" && s.State == "active" && !s.Remote
}

type User struct {
	UID       uint32
	Name      string
	Timestamp uint64
	Display   string
	Sessions  []Session
}

func (u User) SignedIn() bool {
	return slices.ContainsFunc(u.Sessions, Session.SignedIn)
}

func (u User) DisplaySession() (Session, bool) {
	index := slices.IndexFunc(u.Sessions, func(session Session) bool { return session.ID == u.Display })
	if u.Display == "" || index < 0 {
		return Session{}, false
	}
	return u.Sessions[index], true
}

type Queries interface {
	Users() ([]uint32, error)
	User(ctx context.Context, uid uint32) (User, error)
	SessionOf(ctx context.Context, pid uint32) (Session, error)
}

const (
	settle = 200 * time.Millisecond
	poll   = time.Minute
)

type event struct {
	sleep, sleeping bool
}

type watcher struct {
	queries  Queries
	inhibit  func() (io.Closer, error)
	onUser   func(uid uint32, signedIn bool)
	onSleep  func(sleeping bool)
	log      *slog.Logger
	signedIn map[uint32]bool
	sleeping bool
	lock     io.Closer
}

func (w *watcher) start() {
	w.signedIn = map[uint32]bool{}
	w.refresh(false)
	w.hold()
}

func (w *watcher) refresh(report bool) {
	uids, err := w.queries.Users()
	if err != nil {
		w.log.Warn("list logind's users", "error", err)
		return
	}
	for uid := range w.signedIn {
		uids = append(uids, uid)
	}
	slices.Sort(uids)
	for _, uid := range slices.Compact(uids) {
		user, err := w.queries.User(context.Background(), uid)
		if err != nil && !errors.Is(err, ErrNoUser) {
			w.log.Warn("read a logind user", "uid", uid, "error", err)
			continue
		}
		signedIn := err == nil && user.SignedIn()
		if signedIn == w.signedIn[uid] {
			continue
		}
		if signedIn {
			w.signedIn[uid] = true
		} else {
			delete(w.signedIn, uid)
		}
		if report {
			w.onUser(uid, signedIn)
		}
	}
}

func (w *watcher) sleep(sleeping bool) {
	if sleeping == w.sleeping {
		return
	}
	w.sleeping = sleeping
	if sleeping {
		w.onSleep(true)
		w.release()
		return
	}
	w.hold()
	w.onSleep(false)
}

func (w *watcher) hold() {
	if w.lock != nil {
		return
	}
	lock, err := w.inhibit()
	if err != nil {
		w.log.Warn("take logind's delay lock on sleep", "error", err)
		return
	}
	w.lock = lock
}

func (w *watcher) release() {
	if w.lock == nil {
		return
	}
	if err := w.lock.Close(); err != nil {
		w.log.Warn("let go of logind's delay lock on sleep", "error", err)
	}
	w.lock = nil
}

func (w *watcher) run(ctx context.Context, events <-chan event, ticks <-chan time.Time) {
	defer w.release()
	var settled <-chan time.Time
	for {
		select {
		case <-ctx.Done():
			return
		case e, ok := <-events:
			if !ok {
				w.log.Error("lost logind; sign-ins and sleep are no longer followed")
				return
			}
			if e.sleep {
				w.sleep(e.sleeping)
			} else if settled == nil {
				settled = time.After(settle)
			}
		case <-settled:
			settled = nil
			w.refresh(true)
		case <-ticks:
			w.refresh(true)
		}
	}
}

type watch struct {
	cancel context.CancelFunc
	done   <-chan struct{}
	closer io.Closer
	once   sync.Once
	err    error
}

func (w *watch) Close() error {
	w.once.Do(func() {
		w.cancel()
		<-w.done
		w.err = w.closer.Close()
	})
	return w.err
}

func follow(ctx context.Context, w *watcher, events <-chan event, closer io.Closer) Inhibitor {
	ctx, cancel := context.WithCancel(ctx)
	done := make(chan struct{})
	w.start()
	go func() {
		defer close(done)
		ticker := time.NewTicker(poll)
		defer ticker.Stop()
		w.run(ctx, events, ticker.C)
	}()
	return &watch{cancel: cancel, done: done, closer: closer}
}

var interesting = []string{"Active", "Class", "Display", "Sessions", "State", "ActiveSession"}

func changesSignIn(properties []string) bool {
	return slices.ContainsFunc(properties, func(name string) bool { return slices.Contains(interesting, name) })
}
