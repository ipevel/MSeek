package logind

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"slices"
	"sync"
	"time"

	"github.com/godbus/dbus/v5"

	"github.com/ipevel/MSeek/core/internal/product"
)

const (
	destination                      = "org.freedesktop.login1"
	managerPath      dbus.ObjectPath = "/org/freedesktop/login1"
	manager                          = "org.freedesktop.login1.Manager"
	userInterface                    = "org.freedesktop.login1.User"
	sessionInterface                 = "org.freedesktop.login1.Session"
	properties                       = "org.freedesktop.DBus.Properties"

	callTimeout = 5 * time.Second
)

type Bus struct {
	mu   sync.Mutex
	conn *dbus.Conn
	dial func() (*dbus.Conn, error)
}

var _ Queries = (*Bus)(nil)

func System() *Bus {
	return &Bus{dial: func() (*dbus.Conn, error) { return dbus.ConnectSystemBus() }}
}

func (b *Bus) connection() (*dbus.Conn, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.conn != nil && b.conn.Connected() {
		return b.conn, nil
	}
	if b.dial == nil {
		return nil, errors.New("the connection to the system bus is closed")
	}
	conn, err := b.dial()
	if err != nil {
		return nil, fmt.Errorf("connect to the system bus: %w", err)
	}
	b.conn = conn
	return conn, nil
}

func (b *Bus) Close() error {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.conn == nil {
		return nil
	}
	conn := b.conn
	b.conn = nil
	return conn.Close()
}

func (b *Bus) call(ctx context.Context, path dbus.ObjectPath, method string, args []any, results ...any) error {
	conn, err := b.connection()
	if err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(ctx, callTimeout)
	defer cancel()
	return conn.Object(destination, path).CallWithContext(ctx, method, 0, args...).Store(results...)
}

func (b *Bus) properties(ctx context.Context, path dbus.ObjectPath, iface string) (map[string]dbus.Variant, error) {
	var values map[string]dbus.Variant
	err := b.call(ctx, path, properties+".GetAll", []any{iface}, &values)
	return values, err
}

func named(err error, names ...string) bool {
	var reply dbus.Error
	return errors.As(err, &reply) && slices.Contains(names, reply.Name)
}

func gone(err error) bool {
	return named(err, "org.freedesktop.DBus.Error.UnknownObject", "org.freedesktop.DBus.Error.UnknownMethod",
		"org.freedesktop.login1.NoSuchUser", "org.freedesktop.login1.NoSuchSession")
}

func (b *Bus) Users() ([]uint32, error) {
	var users []struct {
		UID  uint32
		Name string
		Path dbus.ObjectPath
	}
	if err := b.call(context.Background(), managerPath, manager+".ListUsers", nil, &users); err != nil {
		return nil, fmt.Errorf("list logind's users: %w", err)
	}
	uids := make([]uint32, 0, len(users))
	for _, user := range users {
		uids = append(uids, user.UID)
	}
	return uids, nil
}

func (b *Bus) User(ctx context.Context, uid uint32) (User, error) {
	var path dbus.ObjectPath
	if err := b.call(ctx, managerPath, manager+".GetUser", []any{uid}, &path); err != nil {
		if named(err, "org.freedesktop.login1.NoSuchUser") {
			return User{}, ErrNoUser
		}
		return User{}, fmt.Errorf("find logind's user %d: %w", uid, err)
	}
	values, err := b.properties(ctx, path, userInterface)
	if gone(err) {
		return User{}, ErrNoUser
	} else if err != nil {
		return User{}, fmt.Errorf("read logind's user %d: %w", uid, err)
	}
	user, sessions, err := decodeUser(values)
	if err != nil {
		return User{}, fmt.Errorf("read logind's user %d: %w", uid, err)
	}
	for _, path := range sessions {
		values, err := b.properties(ctx, path, sessionInterface)
		if gone(err) {
			continue
		} else if err != nil {
			return User{}, fmt.Errorf("read a session of logind's user %d: %w", uid, err)
		}
		session, err := decodeSession(values)
		if err != nil {
			return User{}, fmt.Errorf("read a session of logind's user %d: %w", uid, err)
		}
		user.Sessions = append(user.Sessions, session)
	}
	return user, nil
}

func (b *Bus) SessionOf(ctx context.Context, pid uint32) (Session, error) {
	var path dbus.ObjectPath
	if err := b.call(ctx, managerPath, manager+".GetSessionByPID", []any{pid}, &path); err != nil {
		if named(err, "org.freedesktop.login1.NoSessionForPID") {
			return Session{}, ErrNoSession
		}
		return Session{}, fmt.Errorf("find the logind session of process %d: %w", pid, err)
	}
	values, err := b.properties(ctx, path, sessionInterface)
	if gone(err) {
		return Session{}, ErrNoSession
	} else if err != nil {
		return Session{}, fmt.Errorf("read the logind session of process %d: %w", pid, err)
	}
	session, err := decodeSession(values)
	if err != nil {
		return Session{}, fmt.Errorf("read the logind session of process %d: %w", pid, err)
	}
	return session, nil
}

func (b *Bus) inhibit() (io.Closer, error) {
	var fd dbus.UnixFD
	if err := b.call(context.Background(), managerPath, manager+".Inhibit", []any{"sleep", product.DisplayName,
		"Bring the tunnel down before the machine sleeps", "delay"}, &fd); err != nil {
		return nil, err
	}
	return os.NewFile(uintptr(fd), "logind delay lock"), nil
}

type objectRef struct {
	ID   string
	Path dbus.ObjectPath
}

type userRef struct {
	UID  uint32
	Path dbus.ObjectPath
}

func decodeUser(values map[string]dbus.Variant) (User, []dbus.ObjectPath, error) {
	var user User
	var display objectRef
	var sessions []objectRef
	for name, target := range map[string]any{
		"UID": &user.UID, "Name": &user.Name, "Timestamp": &user.Timestamp, "Display": &display, "Sessions": &sessions,
	} {
		if err := store(values, name, target); err != nil {
			return User{}, nil, err
		}
	}
	user.Display = display.ID
	paths := make([]dbus.ObjectPath, 0, len(sessions))
	for _, session := range sessions {
		paths = append(paths, session.Path)
	}
	return user, paths, nil
}

func decodeSession(values map[string]dbus.Variant) (Session, error) {
	var session Session
	var user userRef
	for name, target := range map[string]any{
		"Id": &session.ID, "User": &user, "Class": &session.Class, "State": &session.State, "Remote": &session.Remote,
	} {
		if err := store(values, name, target); err != nil {
			return Session{}, err
		}
	}
	session.UID = user.UID
	return session, nil
}

func store(values map[string]dbus.Variant, name string, target any) error {
	value, ok := values[name]
	if !ok {
		return fmt.Errorf("logind gave no %s", name)
	}
	if err := value.Store(target); err != nil {
		return fmt.Errorf("logind's %s: %w", name, err)
	}
	return nil
}

func Watch(ctx context.Context, onUser func(uid uint32, signedIn bool), onSleep func(sleeping bool)) (Inhibitor, error) {
	conn, err := dbus.ConnectSystemBus()
	if err != nil {
		return nil, fmt.Errorf("connect to the system bus: %w", err)
	}
	for _, match := range [][]dbus.MatchOption{
		{dbus.WithMatchSender(destination), dbus.WithMatchObjectPath(managerPath), dbus.WithMatchInterface(manager)},
		{dbus.WithMatchSender(destination), dbus.WithMatchPathNamespace(managerPath),
			dbus.WithMatchInterface(properties), dbus.WithMatchMember("PropertiesChanged")},
	} {
		if err := conn.AddMatchSignal(match...); err != nil {
			conn.Close()
			return nil, fmt.Errorf("follow %s: %w", destination, err)
		}
	}
	signals := make(chan *dbus.Signal, 256)
	conn.Signal(signals)
	events := make(chan event)
	ctx, cancel := context.WithCancel(ctx)
	go func() {
		defer close(events)
		for signal := range signals {
			e, ok := eventOf(signal)
			if !ok {
				continue
			}
			select {
			case events <- e:
			case <-ctx.Done():
				return
			}
		}
	}()
	bus := &Bus{conn: conn}
	w := &watcher{queries: bus, inhibit: bus.inhibit, onUser: onUser, onSleep: onSleep, log: slog.Default()}
	inhibitor := follow(ctx, w, events, bus)
	return closing{inhibitor, cancel}, nil
}

type closing struct {
	Inhibitor
	cancel context.CancelFunc
}

func (c closing) Close() error {
	defer c.cancel()
	return c.Inhibitor.Close()
}

func eventOf(signal *dbus.Signal) (event, bool) {
	switch signal.Name {
	case manager + ".PrepareForSleep":
		if len(signal.Body) == 1 {
			if sleeping, ok := signal.Body[0].(bool); ok {
				return event{sleep: true, sleeping: sleeping}, true
			}
		}
		return event{}, false
	case manager + ".UserNew", manager + ".UserRemoved", manager + ".SessionNew", manager + ".SessionRemoved":
		return event{}, true
	case properties + ".PropertiesChanged":
		var names []string
		if len(signal.Body) == 3 {
			if changed, ok := signal.Body[1].(map[string]dbus.Variant); ok {
				for name := range changed {
					names = append(names, name)
				}
			}
			if invalidated, ok := signal.Body[2].([]string); ok {
				names = append(names, invalidated...)
			}
		}
		return event{}, changesSignIn(names)
	}
	return event{}, false
}
