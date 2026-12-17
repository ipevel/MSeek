//go:build linux

package owner

import (
	"context"
	"errors"
	"fmt"
	"math"
	"strconv"
	"strings"

	"github.com/ipevel/MSeek/core/internal/logind"
	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/power"
	"github.com/ipevel/MSeek/core/internal/sysproxy"
)

func Linux(restart func()) Platform {
	return &linuxPlatform{restart: restart, logind: logind.System(), proxies: desktop{}, dirs: rootDirs}
}

type linuxPlatform struct {
	restart func()
	logind  logind.Queries
	proxies proxies
	dirs    dirs
}

type proxies interface {
	Read(user string) (sysproxy.Settings, error)
	Write(user string, settings sysproxy.Settings) error
}

type desktop struct{}

func (desktop) Read(user string) (sysproxy.Settings, error) { return sysproxy.Read(user) }

func (desktop) Write(user string, settings sysproxy.Settings) error {
	return sysproxy.Write(user, settings)
}

func (p *linuxPlatform) Restart() { p.restart() }

func (*linuxPlatform) NetworkReady() bool { return power.NetworkAvailable() }

func (p *linuxPlatform) SecureDir(dir, reader string) error { return p.dirs.secure(dir, reader) }

func (p *linuxPlatform) signedIn(session uint32) (logind.User, error) {
	user, err := p.logind.User(context.Background(), session)
	if errors.Is(err, logind.ErrNoUser) || (err == nil && !user.SignedIn()) {
		return logind.User{}, fmt.Errorf("user %d is not signed in", session)
	}
	return user, err
}

func (p *linuxPlatform) SessionUser(session uint32) (string, error) {
	if _, err := p.signedIn(session); err != nil {
		return "", err
	}
	return strconv.FormatUint(uint64(session), 10), nil
}

func (p *linuxPlatform) SessionLogonTime(session uint32) (int64, error) {
	user, err := p.signedIn(session)
	if err != nil {
		return 0, err
	}
	if user.Timestamp == 0 || user.Timestamp > math.MaxInt64 {
		return 0, fmt.Errorf("logind gave user %d no sign-in time", session)
	}
	return int64(user.Timestamp), nil
}

func (p *linuxPlatform) SignedIn(id string) []uint32 {
	uid, ok := parseUID(id)
	if !ok {
		return nil
	}
	if _, err := p.signedIn(uid); err != nil {
		return nil
	}
	return []uint32{uid}
}

func (p *linuxPlatform) ReadProxy(session uint32) (sysproxy.Settings, error) {
	account, err := p.account(session)
	if err != nil {
		return sysproxy.Settings{}, err
	}
	return p.proxies.Read(account)
}

func (p *linuxPlatform) WriteProxy(session uint32, settings sysproxy.Settings) error {
	account, err := p.account(session)
	if err != nil {
		return err
	}
	return p.proxies.Write(account, settings)
}

func (p *linuxPlatform) account(session uint32) (string, error) {
	user, err := p.signedIn(session)
	if err != nil {
		return "", err
	}
	if user.Name == "" || strings.ContainsAny(user.Name, "@/ \t\n") {
		return strconv.FormatUint(uint64(session), 10), nil
	}
	return user.Name, nil
}

var errNotLocal = errors.New("only a user in an active session at this machine may own the tunnel")

func (p *linuxPlatform) MayClaim(ctx context.Context, caller peer.Identity) error {
	uid, ok := parseUID(caller.UserID)
	if !ok {
		return fmt.Errorf("caller %q has no uid", caller.UserID)
	}
	return p.mayClaim(ctx, uid, callerPID(caller))
}

func callerPID(caller peer.Identity) uint32 { return caller.ProcessID }

func (p *linuxPlatform) mayClaim(ctx context.Context, uid, pid uint32) error {
	if pid != 0 {
		session, err := p.logind.SessionOf(ctx, pid)
		switch {
		case err == nil && session.UID != uid:
			return fmt.Errorf("%w: process %d runs in user %d's session %s", errNotLocal, pid, session.UID, session.ID)
		case err == nil && strings.HasPrefix(session.Class, "user"):
			return activeLocal(session)
		case err != nil && !errors.Is(err, logind.ErrNoSession):
			return fmt.Errorf("find the caller's session: %w", err)
		}
	}
	user, err := p.logind.User(ctx, uid)
	if errors.Is(err, logind.ErrNoUser) {
		return fmt.Errorf("%w: user %d is not signed in", errNotLocal, uid)
	} else if err != nil {
		return fmt.Errorf("find the caller's session: %w", err)
	}
	display, ok := user.DisplaySession()
	if !ok {
		return fmt.Errorf("%w: user %d has no display session", errNotLocal, uid)
	}
	return activeLocal(display)
}

func activeLocal(session logind.Session) error {
	switch {
	case session.ActiveLocal():
		return nil
	case session.Remote:
		return fmt.Errorf("%w: session %s is remote", errNotLocal, session.ID)
	case session.Class != "user":
		return fmt.Errorf("%w: session %s is of class %s", errNotLocal, session.ID, session.Class)
	}
	return fmt.Errorf("%w: session %s is %s, not active", errNotLocal, session.ID, session.State)
}

func parseUID(id string) (uint32, bool) {
	if !ValidUID(id) {
		return 0, false
	}
	uid, err := strconv.ParseUint(id, 10, 32)
	return uint32(uid), err == nil
}
